//! Running `bw` through the host: what goes in its environment, what comes back, and how a failure is told apart.
//!
//! A credential travels in the environment of the program, never in an argument. Nothing `bw` writes is ever quoted:
//! its words are read to tell failures apart and dropped.

use guacara_api::error::is_unsupported;
use guacara_api::guatiao::{Alloc, FromValue, Secret};
use guacara_api::{Answer, EnvVar, Host, Ran, Run};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

/// The variables `bw` reads a credential from. A call that does not set one removes it, so an inherited one is never
/// used.
const CREDENTIALS: [&str; 4] = [
    "BW_SESSION",
    "BW_PASSWORD",
    "BW_CLIENTID",
    "BW_CLIENTSECRET",
];
/// The most `bw` may print before the host stops it: a large vault's whole listing.
const OUTPUT_LIMIT: u64 = 64 * 1024 * 1024;

/// Why a call of `bw` did not give what was asked. Holds no output of `bw`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fail {
    /// The vault is locked, or the session key was refused.
    Locked,
    /// The master password was refused.
    Refused,
    /// The item is not there.
    Missing,
    /// `bw` cannot be used here: not installed, not logged in, or the host runs no program.
    Unavailable(String),
    /// `bw` did not answer just now.
    Unreachable(String),
    /// `bw` answered, and not as it should.
    Garbled,
}

/// What `bw` left: whether it succeeded, what it printed, and what it said of itself.
pub(crate) struct Done {
    pub ok: bool,
    pub output: Secret<String>,
    error: Secret<String>,
}

impl Done {
    /// Whether what `bw` said of itself holds `needle`, in any case. The text is never kept or shown.
    pub(crate) fn says(&self, needle: &str) -> bool {
        self.error.expose().to_lowercase().contains(needle)
    }

    /// What `bw` printed, as one value, when it is JSON.
    pub(crate) fn json<T: FromValue>(&self) -> Result<T, Fail> {
        let value = json::from_str(
            self.output.expose(),
            Alloc::wiping(),
            Presentation::new().wiping(),
        )
        .map_err(|_| Fail::Garbled)?;
        T::from_value(&value).map_err(|_| Fail::Garbled)
    }
}

/// One instance's way of running `bw`.
#[derive(Debug, Clone)]
pub(crate) struct Cli {
    pub program: String,
    pub timeout_ms: u64,
    pub data_dir: Option<String>,
}

impl Cli {
    /// Runs `bw` with `args`, the credentials in `env` and the instance's own state directory.
    pub(crate) fn run(
        &self,
        host: &dyn Host,
        args: &[&str],
        env: &[(&str, &str)],
    ) -> Result<Done, Fail> {
        let mut vars: Vec<EnvVar> = env
            .iter()
            .map(|(name, value)| EnvVar::new(*name, *value))
            .collect();
        if let Some(dir) = &self.data_dir {
            vars.push(EnvVar::new("BITWARDENCLI_APPDATA_DIR", dir.as_str()));
        }
        // A name in both lists would be removed after it was set, so only what is not set is removed.
        let remove: Vec<String> = CREDENTIALS
            .iter()
            .filter(|name| !env.iter().any(|(set, _)| set == *name))
            .map(|name| (*name).to_owned())
            .collect();
        let mut all: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        all.push("--nointeraction".to_owned());
        let mut run = Run::new(self.program.as_str(), all);
        run.env = vars;
        run.remove_env = remove;
        run.timeout_ms = Some(self.timeout_ms);
        run.output_limit = Some(OUTPUT_LIMIT);

        let answer = host.run(run).map_err(|error| {
            if is_unsupported(&error) {
                Fail::Unavailable(
                    "the host runs no program, so the Bitwarden CLI cannot be run".to_owned(),
                )
            } else {
                Fail::Unavailable("the Bitwarden CLI could not be run; is it installed?".to_owned())
            }
        })?;
        let ran = Ran::from_answer(&answer).map_err(|_| Fail::Garbled)?;
        let Some(status) = ran.status else {
            return Err(Fail::Unreachable(
                "the Bitwarden CLI did not answer in time".to_owned(),
            ));
        };
        Ok(Done {
            ok: status == 0,
            output: ran.output,
            error: ran.error,
        })
    }
}
