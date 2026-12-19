//! The admin commands, as subcommands of the server binary. They work on the
//! same database file the running server uses, so a change made here is
//! picked up by the server without a restart.
//!
//! The command line is described to the `clap` crate by the types below.
//! clap reads the words, says what is wrong with them, and writes the help.
//! Help text is given in `about` and `help` attributes. clap would also take
//! it from `///` comments, which this project does not use.

use std::fmt::Write;
use std::path::Path;

use clap::error::ErrorKind;
use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::db::devices::{self, DeviceState};
use crate::db::{shops, store};
use crate::error::{Result, invalid};
use crate::http::admin;
use crate::state::AppState;
use crate::{previews, refresher, registration};

const PROGRAM: &str = "pulseboardserver";

const ABOUT: &str = "Pulseboard server. With no command it runs the server. With one it runs that admin command, then exits.";

const AFTER_HELP: &str = "\
A shop is named by its name, like Tidebreak Outfitters. Capitals do not
matter, and a name of several words needs no quotes.
A device is named by its ID, like AA:BB:CC:DD:EE:FF.

A device never registers itself. `device register` makes its token; put it
on the device with tools/provision.py in the firmware project. That tool can
also register the device by itself, through this server.

For one command's options: pulseboardserver <command> --help
Configuration is read from the environment. See src/config.rs.";

// The whole command line. No command at all runs the server.
#[derive(Parser, Debug)]
#[command(name = PROGRAM, version, about = ABOUT, after_help = AFTER_HELP)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    #[command(about = "Run the server. This is what happens with no command")]
    Serve,
    #[command(subcommand, about = "Add, change and list shops")]
    Shop(ShopCommand),
    #[command(
        subcommand,
        about = "Register, list, move, swap, revoke and remove devices"
    )]
    Device(DeviceCommand),
    #[command(about = "Print a new link to a shop's settings page")]
    SettingsLink {
        #[command(flatten)]
        shop: ShopName,
        #[arg(
            long,
            help = "Stop all of the shop's links working, and print no new one"
        )]
        revoke: bool,
    },
    #[command(about = "Every device: last check-in, battery, data")]
    Status,
    #[command(about = "Write every screen as a PNG, with one sheet of them all")]
    RenderPreviews {
        #[arg(
            long,
            value_name = "name",
            help = "This shop's screens, as its device would get them now. In quotes if it is several words. Without it: the example store's"
        )]
        shop: Option<String>,
        #[arg(
            long,
            value_name = "folder",
            default_value = "previews",
            help = "The folder to write them to"
        )]
        out: String,
    },
    #[command(about = "Copy the database to a new file, safely, while the server runs")]
    Backup {
        #[arg(value_name = "file", help = "The file to write. It must not exist yet")]
        file: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum ShopCommand {
    #[command(about = "Add a shop")]
    Add {
        #[command(flatten)]
        shop: ShopName,
        #[arg(
            long,
            value_name = "IANA zone",
            help = "The shop's time zone, like America/New_York"
        )]
        timezone: String,
        #[arg(long, value_name = "code", help = "The shop's currency, like USD")]
        currency: String,
        // The command as it was when a shop had a domain: the domain came
        // first and the name was this option. It is taken so that it can be
        // refused with a message that says what changed.
        #[arg(long = "name", hide = true)]
        old_name: Option<String>,
    },
    #[command(about = "Change a shop's name, time zone, currency or firmware rollout")]
    Edit {
        #[command(flatten)]
        shop: ShopName,
        #[arg(
            long = "name",
            value_name = "new name",
            help = "Rename the shop. In quotes if it is several words"
        )]
        new_name: Option<String>,
        #[arg(
            long,
            value_name = "zone",
            help = "A new time zone, like America/New_York"
        )]
        timezone: Option<String>,
        #[arg(long, value_name = "code", help = "A new currency, like USD")]
        currency: Option<String>,
        #[arg(
            long,
            value_name = "on|off",
            help = "Send new firmware to every device of this shop"
        )]
        rollout: Option<OnOff>,
    },
    #[command(about = "Every shop: name, time zone, currency, devices")]
    List,
}

#[derive(Subcommand, Debug)]
pub enum DeviceCommand {
    #[command(about = "Register a unit with a shop and print its token, once")]
    Register {
        #[arg(value_name = "device", help = "The unit's ID")]
        device: String,
        #[command(flatten)]
        shop: ShopName,
    },
    #[command(about = "Every device: ID, state, shop")]
    List,
    #[command(about = "Move a registered unit to another shop")]
    Assign {
        #[arg(value_name = "device", help = "The unit's ID")]
        device: String,
        #[command(flatten)]
        shop: ShopName,
    },
    #[command(about = "Replace a broken unit: the new one takes over, the old one is revoked")]
    Swap {
        #[arg(value_name = "old device", help = "The broken unit's ID")]
        old: String,
        #[arg(value_name = "new device", help = "The ID of the unit that takes over")]
        new: String,
    },
    #[command(about = "Stop a unit's token working")]
    Revoke {
        #[arg(value_name = "device", help = "The unit's ID")]
        device: String,
    },
    #[command(about = "Take a revoked unit off the list, with its check-in history")]
    Remove {
        #[arg(value_name = "device", help = "The unit's ID")]
        device: String,
    },
    #[command(about = "Send this unit new firmware, or stop sending it")]
    Rollout {
        #[arg(value_name = "device", help = "The unit's ID")]
        device: String,
        #[arg(value_name = "on|off", help = "on sends it, off stops sending it")]
        state: OnOff,
    },
}

// A shop's name as it was typed: every word left after the command's other
// arguments. So a name of several words can be typed with or without quotes,
// and the command's options can come before or after it. A word that starts
// with `--` is never part of a name: clap refuses one it does not know.
#[derive(Args, Debug)]
pub struct ShopName {
    #[arg(value_name = "shop name", required = true, num_args = 1.., help = "The shop's name. Several words need no quotes")]
    words: Vec<String>,
}

impl ShopName {
    // The words with one space between them.
    fn joined(&self) -> String {
        self.words.join(" ")
    }
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnOff {
    On,
    Off,
}

impl OnOff {
    fn is_on(self) -> bool {
        self == OnOff::On
    }
}

// Run one admin command from its words, as typed after the program's name,
// and return what it prints. Asking for help returns the help.
//
// `main` reads the real command line itself, so that clap can print and
// exit. This is for a caller that already has the words: today, the tests.
pub async fn run(state: &AppState, args: &[String]) -> Result<String> {
    let words = std::iter::once(PROGRAM.to_string()).chain(args.iter().cloned());
    let cli = match Cli::try_parse_from(words) {
        Ok(cli) => cli,
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) =>
        {
            return Ok(error.to_string());
        }
        Err(error) => return Err(invalid(error.to_string().trim_end())),
    };
    match cli.command {
        None | Some(Command::Serve) => Err(invalid(
            "that runs the server. Give an admin command, or `help` for the list",
        )),
        Some(command) => execute(state, command).await,
    }
}

// Carry out one admin command and return what it prints.
pub async fn execute(state: &AppState, command: Command) -> Result<String> {
    let mut out = String::new();
    // `writeln!` to a String cannot fail.
    macro_rules! say {
        ($($arg:tt)*) => { writeln!(out, $($arg)*).expect("writing to a String") };
    }
    match command {
        Command::Serve => return Err(invalid("serve runs the server: it is not an admin command")),

        Command::Shop(ShopCommand::Add {
            shop,
            timezone,
            currency,
            old_name,
        }) => {
            if old_name.is_some() {
                return Err(invalid(
                    "a shop has no domain any more, and its name comes first. Use: shop add <name> --timezone <zone> --currency <code>",
                ));
            }
            let shop = shops::add(&state.db, &shop.joined(), &timezone, &currency).await?;
            say!(
                "Added {}, {}, {}.",
                shop.name,
                shop.timezone.name(),
                shop.currency
            );
        }
        Command::Shop(ShopCommand::Edit {
            shop,
            new_name,
            timezone,
            currency,
            rollout,
        }) => {
            let shop = shops::edit(
                &state.db,
                &shop.joined(),
                new_name.as_deref(),
                timezone.as_deref(),
                currency.as_deref(),
                rollout.map(OnOff::is_on),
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
        Command::Shop(ShopCommand::List) => {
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

        Command::Device(DeviceCommand::Register { device, shop }) => {
            let done = registration::register(state, &device, &shop.joined()).await?;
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
        Command::Device(DeviceCommand::List) => {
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
        Command::Device(DeviceCommand::Assign { device, shop }) => {
            let device = devices::find(&state.db, &device).await?;
            let shop = shops::require(&state.db, &shop.joined()).await?;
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
        Command::Device(DeviceCommand::Swap { old, new }) => {
            let old = devices::find(&state.db, &old).await?;
            let new = devices::find(&state.db, &new).await?;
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
        Command::Device(DeviceCommand::Revoke { device }) => {
            let device = devices::find(&state.db, &device).await?;
            devices::revoke(&state.db, device.id).await?;
            say!(
                "{} is revoked. It will show \"Needs our help\" at its next wake-up.",
                device.mac
            );
        }
        Command::Device(DeviceCommand::Remove { device }) => {
            let device = devices::find(&state.db, &device).await?;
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
        Command::Device(DeviceCommand::Rollout {
            device,
            state: rollout,
        }) => {
            let device = devices::find(&state.db, &device).await?;
            devices::set_rollout(&state.db, device.id, rollout.is_on()).await?;
            say!(
                "Firmware rollout is {} for {}.",
                if rollout.is_on() { "on" } else { "off" },
                device.mac
            );
        }

        Command::SettingsLink { shop, revoke } => {
            let shop = shops::require(&state.db, &shop.joined()).await?;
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

        Command::Status => {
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

        Command::RenderPreviews { shop, out: folder } => {
            let screens = match shop {
                Some(name) => previews::shop_screens(state, &shops::require(&state.db, &name).await?).await?,
                None => previews::example_screens(state).await?,
            };
            let files = previews::write(Path::new(&folder), screens)?;
            say!(
                "Wrote {} files to {folder}/, including contact_sheet.png.",
                files.len()
            );
        }

        Command::Backup { file: path } => {
            if Path::new(&path).exists() {
                return Err(invalid(format!(
                    "{path} already exists. Backups never overwrite a file"
                )));
            }
            // SQLite writes a consistent copy even while the server is busy.
            sqlx::query("VACUUM INTO ?")
                .bind(&path)
                .execute(&state.db)
                .await?;
            let size = std::fs::metadata(&path)?.len();
            say!("Wrote {path} ({size} bytes). It names every shop and device: keep it private.");
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    fn parse(words: &[&str]) -> std::result::Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once(PROGRAM).chain(words.iter().copied()))
    }

    // clap's own check of the types above: no two options with one name, no
    // argument after one that takes every word left, and so on.
    #[test]
    fn the_command_line_is_put_together_properly() {
        Cli::command().debug_assert();
    }

    #[test]
    fn no_command_runs_the_server() {
        assert!(parse(&[]).unwrap().command.is_none());
        assert!(matches!(
            parse(&["serve"]).unwrap().command,
            Some(Command::Serve)
        ));
    }

    #[test]
    fn a_shops_name_is_every_word_that_is_left() {
        for words in [
            &["settings-link", "Tidebreak Outfitters"][..],
            &["settings-link", "Tidebreak", "Outfitters"],
        ] {
            let Some(Command::SettingsLink { shop, revoke }) = parse(words).unwrap().command else {
                panic!("{words:?} is not settings-link");
            };
            assert_eq!(shop.joined(), "Tidebreak Outfitters");
            assert!(!revoke);
        }
        // A switch after a name of several words is still the switch.
        let Some(Command::SettingsLink { shop, revoke }) = parse(&["settings-link", "Tidebreak", "Outfitters", "--revoke"])
            .unwrap()
            .command
        else {
            panic!("not settings-link");
        };
        assert_eq!(shop.joined(), "Tidebreak Outfitters");
        assert!(revoke);
        // The name comes after the device's ID.
        let Some(Command::Device(DeviceCommand::Register { device, shop })) = parse(&[
            "device",
            "register",
            "AA:BB:CC:DD:EE:01",
            "Tidebreak",
            "Outfitters",
        ])
        .unwrap()
        .command
        else {
            panic!("not device register");
        };
        assert_eq!(device, "AA:BB:CC:DD:EE:01");
        assert_eq!(shop.joined(), "Tidebreak Outfitters");
        // A command that names a shop cannot be given without one.
        let missing = parse(&["settings-link"]).unwrap_err();
        assert_eq!(missing.kind(), ErrorKind::MissingRequiredArgument);
        assert!(missing.to_string().contains("<shop name>"), "{missing}");
    }

    #[test]
    fn options_go_before_or_after_the_name() {
        for words in [
            &[
                "shop",
                "add",
                "Second",
                "Shop",
                "--timezone",
                "Australia/Sydney",
                "--currency",
                "AUD",
            ][..],
            &[
                "shop",
                "add",
                "--timezone",
                "Australia/Sydney",
                "Second",
                "Shop",
                "--currency",
                "AUD",
            ],
            &[
                "shop",
                "add",
                "--timezone",
                "Australia/Sydney",
                "--currency",
                "AUD",
                "Second Shop",
            ],
        ] {
            let Some(Command::Shop(ShopCommand::Add {
                shop,
                timezone,
                currency,
                old_name,
            })) = parse(words).unwrap().command
            else {
                panic!("{words:?} is not shop add");
            };
            assert_eq!(shop.joined(), "Second Shop");
            assert_eq!(
                (timezone.as_str(), currency.as_str()),
                ("Australia/Sydney", "AUD")
            );
            assert_eq!(old_name, None);
        }
        // Both are needed, and the mistake names what is missing.
        let missing = parse(&["shop", "add", "Third"]).unwrap_err().to_string();
        assert!(
            missing.contains("--timezone") && missing.contains("--currency"),
            "{missing}"
        );
    }

    #[test]
    fn a_mistyped_option_is_not_taken_for_part_of_the_name() {
        let typo = parse(&["settings-link", "Tidebreak", "--revok"]).unwrap_err();
        assert_eq!(typo.kind(), ErrorKind::UnknownArgument);
        let typo = typo.to_string();
        assert!(
            typo.contains("--revok") && typo.contains("--revoke"),
            "{typo}"
        );
    }

    #[test]
    fn rollout_is_on_or_off_and_nothing_else() {
        let Some(Command::Device(DeviceCommand::Rollout { state, .. })) = parse(&["device", "rollout", "AA:BB:CC:DD:EE:01", "off"])
            .unwrap()
            .command
        else {
            panic!("not device rollout");
        };
        assert!(!state.is_on());
        let Some(Command::Shop(ShopCommand::Edit {
            rollout, new_name, ..
        })) = parse(&[
            "shop",
            "edit",
            "second",
            "shop",
            "--rollout",
            "on",
            "--name",
            "Third Shop",
        ])
        .unwrap()
        .command
        else {
            panic!("not shop edit");
        };
        assert_eq!(rollout, Some(OnOff::On));
        assert_eq!(new_name.as_deref(), Some("Third Shop"));
        let wrong = parse(&["device", "rollout", "AA:BB:CC:DD:EE:01", "maybe"]).unwrap_err();
        assert_eq!(wrong.kind(), ErrorKind::InvalidValue);
    }

    #[test]
    fn help_lists_every_command() {
        let help = parse(&["help"]).unwrap_err();
        assert_eq!(help.kind(), ErrorKind::DisplayHelp);
        let help = help.to_string();
        for command in [
            "serve",
            "shop",
            "device",
            "settings-link",
            "status",
            "render-previews",
            "backup",
        ] {
            assert!(
                help.contains(&format!("\n  {command} ")),
                "{command} is not in:\n{help}"
            );
        }
        assert!(help.contains("A device never registers itself."), "{help}");
    }
}
