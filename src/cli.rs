//! The admin commands, as subcommands of the server binary. They work on the
//! same database file the running server uses, so a change made here is
//! picked up by the server without a restart.

use std::fmt::Write;
use std::path::Path;

use crate::db::devices::{self, DeviceState};
use crate::db::{shops, store};
use crate::error::{Result, invalid};
use crate::http::admin;
use crate::state::AppState;
use crate::{previews, refresher, registration};

pub const USAGE: &str = "\
Pulseboard server

  pulseboardserver                       run the server
  pulseboardserver <command>             run one admin command, then exit

Shops (a shop is named by its name, like Tidebreak Outfitters; capitals do not matter)
  shop add <name> --timezone <IANA zone> --currency <code>
  shop edit <name> [--name <new name>] [--timezone <zone>] [--currency <code>] [--rollout on|off]
  shop list

Devices (a device is named by its ID, like AA:BB:CC:DD:EE:FF)
  device register <device> <shop name>   register a unit with a shop and print its token, once
  device list
  device assign <device> <shop name>     move a registered unit to another shop
  device swap <old device> <new device>  replace a broken unit
  device revoke <device>                 stop a unit's token working
  device remove <device>                 take a revoked unit off the list, with its check-in history
  device rollout <device> on|off         send this unit new firmware

A device never registers itself. `device register` makes its token; put it
on the device with tools/provision.py in the firmware project. That tool can
also register the device by itself, through this server.

Settings and checks
  settings-link <shop name>              print a new link to the shop's settings page
  settings-link <shop name> --revoke     stop all of the shop's links working
  status                                 every device: last check-in, battery, data
  render-previews [--shop <name>] [--out <folder>]
                                         write every screen as a PNG (default folder: previews)
  backup <file>                          copy the database to a new file, safely, while the server runs

Configuration is read from the environment. See src/config.rs.
";

// The value after `--name`, removed from `args` along with the flag.
fn take_flag(args: &mut Vec<String>, flag: &str) -> Result<Option<String>> {
    let Some(i) = args.iter().position(|a| a == flag) else {
        return Ok(None);
    };
    if i + 1 >= args.len() {
        return Err(invalid(format!("{flag} needs a value")));
    }
    let value = args.remove(i + 1);
    args.remove(i);
    Ok(Some(value))
}

fn take_switch(args: &mut Vec<String>, switch: &str) -> bool {
    match args.iter().position(|a| a == switch) {
        Some(i) => {
            args.remove(i);
            true
        }
        None => false,
    }
}

fn on_off(text: &str) -> Result<bool> {
    match text {
        "on" => Ok(true),
        "off" => Ok(false),
        other => Err(invalid(format!("expected on or off, not {other}"))),
    }
}

// A shop's name: every argument from `i` on. A name of several words can be
// typed with or without quotes. The command's own options are taken out
// before this is called, so one still here is a mistake, not part of a name.
fn shop_name(args: &[String], i: usize) -> Result<String> {
    need(args, i, "the shop's name")?;
    if let Some(option) = args[i..].iter().find(|a| a.starts_with("--")) {
        return Err(invalid(format!(
            "{option} is not an option of this command"
        )));
    }
    Ok(args[i..].join(" "))
}

fn need<'a>(args: &'a [String], i: usize, what: &str) -> Result<&'a str> {
    args.get(i).map(String::as_str).ok_or_else(|| {
        invalid(format!(
            "missing {what}. Run with no arguments, or `help`, for usage"
        ))
    })
}

// Run one admin command and return what it prints.
pub async fn run(state: &AppState, args: &[String]) -> Result<String> {
    let mut args = args.to_vec();
    let mut out = String::new();
    // `writeln!` to a String cannot fail.
    macro_rules! say {
        ($($arg:tt)*) => { writeln!(out, $($arg)*).expect("writing to a String") };
    }
    let command = need(&args, 0, "a command")?.to_string();
    let sub = args.get(1).cloned().unwrap_or_default();
    match (command.as_str(), sub.as_str()) {
        ("help", _) | ("--help", _) | ("-h", _) => out.push_str(USAGE),

        ("shop", "add") => {
            // The command as it was when a shop had a domain.
            if take_flag(&mut args, "--name")?.is_some() {
                return Err(invalid(
                    "a shop has no domain any more, and its name comes first. Use: shop add <name> --timezone <zone> --currency <code>",
                ));
            }
            let timezone = take_flag(&mut args, "--timezone")?;
            let currency = take_flag(&mut args, "--currency")?;
            let name = shop_name(&args, 2)?;
            let timezone = timezone.ok_or_else(|| invalid("--timezone is needed, like America/New_York"))?;
            let currency = currency.ok_or_else(|| invalid("--currency is needed, like USD"))?;
            let shop = shops::add(&state.db, &name, &timezone, &currency).await?;
            say!(
                "Added {}, {}, {}.",
                shop.name,
                shop.timezone.name(),
                shop.currency
            );
        }
        ("shop", "edit") => {
            let new_name = take_flag(&mut args, "--name")?;
            let timezone = take_flag(&mut args, "--timezone")?;
            let currency = take_flag(&mut args, "--currency")?;
            let rollout = take_flag(&mut args, "--rollout")?
                .map(|v| on_off(&v))
                .transpose()?;
            let name = shop_name(&args, 2)?;
            let shop = shops::edit(
                &state.db,
                &name,
                new_name.as_deref(),
                timezone.as_deref(),
                currency.as_deref(),
                rollout,
            )
            .await?;
            // A new time zone or currency changes the numbers.
            refresher::refresh_shop(state, &shop, true).await;
            say!(
                "{}, {}, {}, firmware rollout {}.",
                shop.name,
                shop.timezone.name(),
                shop.currency,
                if shop.ota_rollout { "on" } else { "off" }
            );
        }
        ("shop", "list") => {
            let all = shops::list(&state.db).await?;
            if all.is_empty() {
                say!("No shops yet. Add one with: shop add");
            }
            let devices = devices::list(&state.db).await?;
            for shop in all {
                let count = devices
                    .iter()
                    .filter(|d| d.shop_id == Some(shop.id) && d.state != DeviceState::Revoked)
                    .count();
                say!(
                    "{}  {}  {}  {count} device{}",
                    shop.name,
                    shop.timezone.name(),
                    shop.currency,
                    if count == 1 { "" } else { "s" }
                );
            }
        }

        ("device", "register") => {
            let device_id = need(&args, 2, "the device's ID")?;
            let name = shop_name(&args, 3)?;
            let done = registration::register(state, device_id, &name).await?;
            say!("Registered {} for {}.", done.device.mac, done.shop.name);
            if done.replaced {
                say!("It was registered before. Its old token no longer works.");
            }
            say!("");
            say!("Its token, shown only this once:");
            say!("");
            say!("  {}", done.token);
            say!("");
            say!("Put it on the device now. In the firmware project:");
            say!(
                "  python3 tools/provision.py --port <port> --server {} --token {}",
                state.config.public_url,
                done.token
            );
        }
        ("device", "list") => {
            let rows = admin::statuses(state).await?;
            if rows.is_empty() {
                say!("No devices yet. Register one with: device register <device ID> <shop name>");
            }
            for r in rows {
                let d = &r.device;
                say!(
                    "{}  {}  {}",
                    d.mac,
                    d.state.label(),
                    r.shop
                        .as_ref()
                        .map(|s| s.name.as_str())
                        .unwrap_or("no shop")
                );
            }
        }
        ("device", "assign") => {
            let device = devices::find(&state.db, need(&args, 2, "the device")?).await?;
            let shop = shops::require(&state.db, &shop_name(&args, 3)?).await?;
            if device.state == DeviceState::Revoked {
                return Err(invalid(format!(
                    "{} is revoked. Register it again with: device register",
                    device.mac
                )));
            }
            devices::assign(&state.db, device.id, shop.id).await?;
            refresher::refresh_shop(state, &shop, false).await;
            say!("{} now shows {}.", device.mac, shop.name);
        }
        ("device", "swap") => {
            let old = devices::find(&state.db, need(&args, 2, "the old device")?).await?;
            let new = devices::find(&state.db, need(&args, 3, "the new device")?).await?;
            if old.id == new.id {
                return Err(invalid("the old and new device are the same"));
            }
            devices::swap(&state.db, &old, &new).await?;
            say!(
                "{} takes over from {}, which is now revoked.",
                new.mac,
                old.mac
            );
        }
        ("device", "revoke") => {
            let device = devices::find(&state.db, need(&args, 2, "the device")?).await?;
            devices::revoke(&state.db, device.id).await?;
            say!(
                "{} is revoked. It will show \"Needs our help\" at its next wake-up.",
                device.mac
            );
        }
        ("device", "remove") => {
            let device = devices::find(&state.db, need(&args, 2, "the device")?).await?;
            if !devices::remove(&state.db, device.id).await? {
                return Err(invalid(format!(
                    "{} is still registered. Revoke it first with: device revoke {}",
                    device.mac, device.mac
                )));
            }
            say!(
                "{} is removed, with its check-in history. Register it again to bring it back.",
                device.mac
            );
        }
        ("device", "rollout") => {
            let device = devices::find(&state.db, need(&args, 2, "the device")?).await?;
            let on = on_off(need(&args, 3, "on or off")?)?;
            devices::set_rollout(&state.db, device.id, on).await?;
            say!(
                "Firmware rollout is {} for {}.",
                if on { "on" } else { "off" },
                device.mac
            );
        }

        ("settings-link", _) => {
            let revoke = take_switch(&mut args, "--revoke");
            let shop = shops::require(&state.db, &shop_name(&args, 1)?).await?;
            if revoke {
                let n = store::revoke_settings_links(&state.db, shop.id).await?;
                say!(
                    "Revoked {n} link{} for {}.",
                    if n == 1 { "" } else { "s" },
                    shop.name
                );
            } else {
                let link = store::create_settings_link(&state.db, shop.id).await?;
                say!("{}/s/{link}", state.config.public_url);
                say!(
                    "Anyone with this link can change {}'s settings. Revoke it with: settings-link \"{}\" --revoke",
                    shop.name,
                    shop.name
                );
            }
        }

        ("status", _) => {
            let now = state.clock.now();
            let rows = admin::statuses(state).await?;
            let silent = rows.iter().filter(|r| r.is_silent).count();
            let low = rows.iter().filter(|r| r.low_battery).count();
            say!(
                "{} devices, {silent} silent for over {} hours, {low} under {}% battery.",
                rows.len(),
                admin::SILENT_AFTER_HOURS,
                admin::LOW_BATTERY_PERCENT
            );
            if state.warehouse.is_example() {
                say!("Every shop is showing example data: no warehouse is connected yet.");
            }
            for r in &rows {
                let d = &r.device;
                let seen = d
                    .last_seen_at
                    .map(|at| admin::ago(now, at))
                    .unwrap_or_else(|| "never".into());
                say!(
                    "{}  {}  last seen {seen}{}  battery {}{}  screen {}  firmware {}{}",
                    d.mac,
                    r.shop
                        .as_ref()
                        .map(|s| s.name.as_str())
                        .unwrap_or(d.state.label()),
                    if r.is_silent { " (SILENT)" } else { "" },
                    d.last
                        .battery_percent
                        .map(|p| format!("{p}%"))
                        .unwrap_or_else(|| "-".into()),
                    if r.low_battery { " (LOW)" } else { "" },
                    d.showing(),
                    d.last.firmware.as_deref().unwrap_or("-"),
                    if r.errors.is_empty() {
                        String::new()
                    } else {
                        format!("  PROBLEMS: {}", r.errors.join("; "))
                    },
                );
            }
        }

        ("render-previews", _) => {
            let folder = take_flag(&mut args, "--out")?.unwrap_or_else(|| "previews".into());
            let screens = match take_flag(&mut args, "--shop")? {
                Some(name) => previews::shop_screens(state, &shops::require(&state.db, &name).await?).await?,
                None => previews::example_screens(state).await?,
            };
            let files = previews::write(Path::new(&folder), screens)?;
            say!(
                "Wrote {} files to {folder}/, including contact_sheet.png.",
                files.len()
            );
        }

        ("backup", _) => {
            let path = need(&args, 1, "the file to write the backup to")?;
            if Path::new(path).exists() {
                return Err(invalid(format!(
                    "{path} already exists. Backups never overwrite a file"
                )));
            }
            // SQLite writes a consistent copy even while the server is busy.
            sqlx::query("VACUUM INTO ?")
                .bind(path)
                .execute(&state.db)
                .await?;
            let size = std::fs::metadata(path)?.len();
            say!("Wrote {path} ({size} bytes). It names every shop and device: keep it private.");
        }

        (other, _) => {
            return Err(invalid(format!(
                "unknown command: {other}. Run `pulseboardserver help` for the list"
            )));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_are_taken_out_of_the_arguments() {
        let mut args: Vec<String> = [
            "shop",
            "edit",
            "--name",
            "Tidebreak Outfitters",
            "Tidebreak",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            take_flag(&mut args, "--name").unwrap().as_deref(),
            Some("Tidebreak Outfitters")
        );
        assert_eq!(args, ["shop", "edit", "Tidebreak"]);
        assert_eq!(take_flag(&mut args, "--currency").unwrap(), None);
        let mut args: Vec<String> = ["shop", "add", "--name"].map(String::from).to_vec();
        assert!(take_flag(&mut args, "--name").is_err());
    }

    #[test]
    fn a_shops_name_is_every_word_that_is_left() {
        let quoted: Vec<String> = ["settings-link", "Tidebreak Outfitters"]
            .map(String::from)
            .to_vec();
        let bare: Vec<String> = ["settings-link", "Tidebreak", "Outfitters"]
            .map(String::from)
            .to_vec();
        assert_eq!(shop_name(&quoted, 1).unwrap(), "Tidebreak Outfitters");
        assert_eq!(shop_name(&bare, 1).unwrap(), "Tidebreak Outfitters");
        assert!(
            shop_name(&bare[..1], 1)
                .unwrap_err()
                .to_string()
                .contains("the shop's name")
        );
        // A mistyped option is not taken for part of the name.
        let typo: Vec<String> = ["settings-link", "Tidebreak", "--revok"]
            .map(String::from)
            .to_vec();
        assert!(
            shop_name(&typo, 1)
                .unwrap_err()
                .to_string()
                .contains("--revok is not an option")
        );
    }
}
