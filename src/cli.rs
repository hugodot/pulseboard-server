//! The admin commands, as subcommands of the server binary. They work on the
//! same database file the running server uses, so a change made here is
//! picked up by the server without a restart.

use std::fmt::Write;
use std::path::Path;

use crate::db::devices::{self, DeviceState, Imported};
use crate::db::{shops, store};
use crate::error::{Result, invalid};
use crate::http::admin;
use crate::state::AppState;
use crate::{data::example, previews, refresher, token};

pub const USAGE: &str = "\
Pulseboard server

  pulseboardserver                       run the server
  pulseboardserver <command>             run one admin command, then exit

Shops
  shop add <domain> --name <name> --timezone <IANA zone> --currency <code>
  shop edit <domain> [--name <name>] [--timezone <zone>] [--currency <code>] [--rollout on|off]
  shop list
  shop example-connections <domain> [off]   pretend ad and Shopify accounts are connected

Devices (a device is named by its ID, AA:BB:CC:DD:EE:FF, or its pair code)
  import-factory <factory_records.csv>   add provisioned units; safe to repeat
  device list
  device assign <device> <shop domain>   link a unit to a shop
  device swap <old device> <new device>  replace a broken unit
  device revoke <device>                 stop a unit's token working
  device rollout <device> on|off         send this unit new firmware

Settings and checks
  settings-link <shop domain>            print a new link to the shop's settings page
  settings-link <shop domain> --revoke   stop all of the shop's links working
  status                                 every device: last check-in, battery, data
  render-previews [--shop <domain>] [--out <folder>]
                                         write every screen as a PNG (default folder: previews)
  backup <file>                          copy the database to a new file, safely, while the server runs

Configuration is read from the environment. See README.md.
";

/// The value after `--name`, removed from `args` along with the flag.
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

fn need<'a>(args: &'a [String], i: usize, what: &str) -> Result<&'a str> {
    args.get(i).map(String::as_str).ok_or_else(|| {
        invalid(format!(
            "missing {what}. Run with no arguments, or `help`, for usage"
        ))
    })
}

/// Run one admin command and return what it prints.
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
            let name = take_flag(&mut args, "--name")?;
            let timezone = take_flag(&mut args, "--timezone")?;
            let currency = take_flag(&mut args, "--currency")?;
            let domain = need(&args, 2, "the shop's domain")?;
            let name = name.ok_or_else(|| {
                invalid("--name is needed: the store's name as shown on the device")
            })?;
            let timezone =
                timezone.ok_or_else(|| invalid("--timezone is needed, like America/New_York"))?;
            let currency = currency.ok_or_else(|| invalid("--currency is needed, like USD"))?;
            let shop = shops::add(&state.db, domain, &name, &timezone, &currency).await?;
            say!(
                "Added {} ({}), {}, {}.",
                shop.name,
                shop.domain,
                shop.timezone.name(),
                shop.currency
            );
        }
        ("shop", "edit") => {
            let name = take_flag(&mut args, "--name")?;
            let timezone = take_flag(&mut args, "--timezone")?;
            let currency = take_flag(&mut args, "--currency")?;
            let rollout = take_flag(&mut args, "--rollout")?
                .map(|v| on_off(&v))
                .transpose()?;
            let domain = need(&args, 2, "the shop's domain")?;
            let shop = shops::edit(
                &state.db,
                domain,
                name.as_deref(),
                timezone.as_deref(),
                currency.as_deref(),
                rollout,
            )
            .await?;
            // A new time zone or currency changes the numbers.
            refresher::refresh_shop(state, &shop, true).await;
            say!(
                "{} ({}), {}, {}, firmware rollout {}.",
                shop.name,
                shop.domain,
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
                    "{}  {}  {}  {}  {count} device{}",
                    shop.domain,
                    shop.name,
                    shop.timezone.name(),
                    shop.currency,
                    if count == 1 { "" } else { "s" }
                );
            }
        }
        ("shop", "example-connections") => {
            let shop = shops::require(&state.db, need(&args, 2, "the shop's domain")?).await?;
            let key = state.config.master_key.as_ref().ok_or_else(|| {
                invalid("set PULSEBOARD_MASTER_KEY first: connections are stored encrypted")
            })?;
            let turn_off = args.get(3).map(String::as_str) == Some("off");
            for kind in ["meta", "google_ads", "shopify"] {
                if turn_off {
                    // Only remove the pretend ones, never a real connection.
                    let pretend = store::credential(&state.db, key, shop.id, kind)
                        .await?
                        .is_some_and(|(_, d)| example::is_example(&d));
                    if pretend {
                        store::delete_credential(&state.db, shop.id, kind).await?;
                    }
                } else {
                    store::put_credential(
                        &state.db,
                        key,
                        shop.id,
                        kind,
                        example::SECRET,
                        &example::detail(),
                    )
                    .await?;
                }
            }
            refresher::refresh_shop(state, &shop, false).await;
            say!(
                "Example ad and Shopify connections are {} for {}.",
                if turn_off { "off" } else { "on" },
                shop.domain
            );
        }

        ("import-factory", _) => {
            let path = need(&args, 1, "the path to factory_records.csv")?;
            let text = std::fs::read_to_string(path)
                .map_err(|e| invalid(format!("cannot read {path}: {e}")))?;
            out.push_str(&import_factory(state, &text).await?);
        }

        ("device", "list") => {
            let rows = admin::statuses(state).await?;
            if rows.is_empty() {
                say!("No devices yet. Import factory_records.csv with: import-factory");
            }
            for r in rows {
                let d = &r.device;
                let shop = r
                    .shop
                    .as_ref()
                    .map(|s| s.domain.clone())
                    .unwrap_or_else(|| match &d.pair_code {
                        Some(code) => format!("not linked (pair code {code})"),
                        None => "not linked".into(),
                    });
                say!(
                    "{}  {}  {}  {}",
                    d.mac,
                    d.state.as_str(),
                    if d.factory { "factory" } else { "development" },
                    shop
                );
            }
        }
        ("device", "assign") => {
            let device = devices::find(&state.db, need(&args, 2, "the device")?).await?;
            let shop = shops::require(&state.db, need(&args, 3, "the shop's domain")?).await?;
            if device.state == DeviceState::Revoked {
                return Err(invalid(format!(
                    "{} is revoked and cannot be linked",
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
            let shop = shops::require(&state.db, need(&args, 1, "the shop's domain")?).await?;
            if revoke {
                let n = store::revoke_settings_links(&state.db, shop.id).await?;
                say!(
                    "Revoked {n} link{} for {}.",
                    if n == 1 { "" } else { "s" },
                    shop.domain
                );
            } else {
                let link = store::create_settings_link(&state.db, shop.id).await?;
                say!("{}/s/{link}", state.config.public_url);
                say!(
                    "Anyone with this link can change {}'s settings. Revoke it with: settings-link {} --revoke",
                    shop.name,
                    shop.domain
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
                        .map(|s| s.domain.as_str())
                        .unwrap_or(d.state.as_str()),
                    if r.is_silent { " (SILENT)" } else { "" },
                    d.last
                        .battery_percent
                        .map(|p| format!("{p}%"))
                        .unwrap_or_else(|| "-".into()),
                    if r.low_battery { " (LOW)" } else { "" },
                    d.current_screen.as_deref().unwrap_or("-"),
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
                Some(domain) => {
                    previews::shop_screens(state, &shops::require(&state.db, &domain).await?)
                        .await?
                }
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
            say!(
                "Wrote {path} ({size} bytes). It holds encrypted credentials: keep it as safe as the master key."
            );
        }

        (other, _) => {
            return Err(invalid(format!(
                "unknown command: {other}. Run `pulseboardserver help` for the list"
            )));
        }
    }
    Ok(out)
}

/// Split one CSV line into fields. Handles quoted fields with commas and
/// doubled quotes, which is all Python's csv module writes here.
fn csv_fields(line: &str) -> Vec<String> {
    let (mut fields, mut field, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => fields.push(std::mem::take(&mut field)),
            (c, _) => field.push(c),
        }
    }
    fields.push(field);
    fields
}

/// Import `factory_records.csv` (written by the firmware's
/// `tools/provision.py`). Only a hash of each token is stored, and no token
/// is ever printed. Importing the same file again changes nothing.
pub async fn import_factory(state: &AppState, csv: &str) -> Result<String> {
    let mut lines = csv.lines().filter(|l| !l.trim().is_empty());
    let header = csv_fields(lines.next().ok_or_else(|| invalid("the file is empty"))?);
    let column = |name: &str| {
        header
            .iter()
            .position(|h| h.trim() == name)
            .ok_or_else(|| invalid(format!("the file has no {name} column")))
    };
    let (mac, device_token, shop) = (column("mac")?, column("device_token")?, column("shop")?);

    let (mut added, mut unchanged, mut updated) = (0, 0, 0);
    let mut skipped = Vec::new();
    for (i, line) in lines.enumerate() {
        let row = i + 2; // The header is row 1.
        let fields = csv_fields(line);
        let get = |col: usize| fields.get(col).map(|f| f.trim()).unwrap_or_default();
        if get(device_token).is_empty() || get(mac).is_empty() {
            skipped.push(format!("row {row}: no device ID or token"));
            continue;
        }
        if get(shop).is_empty() {
            skipped.push(format!("row {row} ({}): no shop. Provision with --shop, or link it later with: device assign", get(mac)));
            continue;
        }
        let Some(found) = shops::by_domain(&state.db, get(shop)).await? else {
            skipped.push(format!(
                "row {row} ({}): no shop called {}. Add it with: shop add",
                get(mac),
                get(shop)
            ));
            continue;
        };
        match devices::import_factory(
            &state.db,
            get(mac),
            &token::hash(get(device_token)),
            found.id,
        )
        .await
        {
            Ok(Imported::Added) => added += 1,
            Ok(Imported::Unchanged) => unchanged += 1,
            Ok(Imported::Updated) => updated += 1,
            Err(error) => skipped.push(format!("row {row}: {error}")),
        }
    }
    let mut out =
        format!("{added} added, {unchanged} already there, {updated} moved to another shop.\n");
    for line in &skipped {
        out.push_str(&format!("Skipped {line}\n"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_lines_split_like_pythons_writer() {
        assert_eq!(csv_fields("a,b,,d"), vec!["a", "b", "", "d"]);
        assert_eq!(
            csv_fields(r#"x,"Smith, Jones & Co","say ""hi""",z"#),
            vec!["x", "Smith, Jones & Co", "say \"hi\"", "z"]
        );
        assert_eq!(csv_fields(""), vec![""]);
    }

    #[test]
    fn flags_are_taken_out_of_the_arguments() {
        let mut args: Vec<String> = [
            "shop",
            "add",
            "--name",
            "Tidebreak Outfitters",
            "a.myshopify.com",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            take_flag(&mut args, "--name").unwrap().as_deref(),
            Some("Tidebreak Outfitters")
        );
        assert_eq!(args, ["shop", "add", "a.myshopify.com"]);
        assert_eq!(take_flag(&mut args, "--currency").unwrap(), None);
        let mut args: Vec<String> = ["shop", "add", "--name"].map(String::from).to_vec();
        assert!(take_flag(&mut args, "--name").is_err());
    }
}
