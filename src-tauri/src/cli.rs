//! `launcher-cli`: de launcher zonder venster. In een AppImage zit hij achter `--cli`.

use crate::commands::{self, Session};
use crate::launcher::{Launcher, Who};
use openaec_command::cli::{main, Tool};
use openaec_command::Host;
use std::sync::Arc;

pub fn run(args: impl IntoIterator<Item = String>) -> i32 {
    main(
        &Tool {
            app: "launcher",
            name: "OpenAEC Installer",
            version: env!("CARGO_PKG_VERSION"),
            commands: commands::list(),
            // De launcher werkt niet met bestanden van de gebruiker.
            headless: |_, file| match file {
                Some(_) => Err("The launcher does not open files.".into()),
                None => Ok(Box::new(Session { launcher: Arc::new(Launcher::new(|| {})), who: Who::Nobody, finish: None }) as Box<dyn Host>),
            },
            program: &["openaec-installer"],
        },
        args,
    )
}
