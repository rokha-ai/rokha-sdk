use crate::api_client::{RokhaClient, SCHEMA_VERSION};
use crate::credentials;
use crate::theme::{self, Theme};
use std::time::Duration;

pub async fn version() {
    let t = Theme::detect();
    println!("{} {}", t.ice_bold("ro"), t.text(env!("CARGO_PKG_VERSION")));
    println!("{} {}", t.dim("schema"), t.text(SCHEMA_VERSION));
}

/// `ro status` — scriptable three-line check: identity, remote, schema.
/// (`ro doctor` is the full check with fixes.)
pub async fn run(client: &RokhaClient) -> i32 {
    let t = Theme::detect();
    println!("{} {}", t.ice_bold("rokha"), t.dim(client.base_url()));

    let id = match credentials::load() {
        Some(c) if c.expired() => format!("{} sign-in expired · ro login", t.warn()),
        Some(c) => format!(
            "{} {} {}",
            t.check(),
            t.text(&theme::short(&c.identity.identity)),
            t.dim(&format!("({})", c.identity.auth_method))
        ),
        None => format!("{} not signed in · ro login", t.cross()),
    };
    println!("  {}  {id}", t.dim("identity"));

    let http = reqwest::Client::builder()
        .user_agent(crate::api_client::USER_AGENT)
        .timeout(Duration::from_millis(4000))
        .build()
        .unwrap_or_default();
    let up = match http
        .get(format!("{}/health", client.base_url()))
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => {
            println!("  {}  {} reachable", t.dim("remote  "), t.check());
            true
        }
        Ok(r) => {
            println!(
                "  {}  {} HTTP {}",
                t.dim("remote  "),
                t.cross(),
                r.status().as_u16()
            );
            false
        }
        Err(e) => {
            println!(
                "  {}  {} unreachable ({})",
                t.dim("remote  "),
                t.cross(),
                theme::trunc(&e.to_string(), 60)
            );
            false
        }
    };
    if !up {
        println!("  {}  —", t.dim("schema  "));
        return 1;
    }
    match client.schema_version().await {
        Ok(sv) if sv.version == SCHEMA_VERSION => {
            println!(
                "  {}  {} {}",
                t.dim("schema  "),
                t.check(),
                t.dim(&format!("{} (matches)", sv.version))
            );
            0
        }
        Ok(sv) => {
            println!(
                "  {}  {} server {} · cli {}",
                t.dim("schema  "),
                t.warn(),
                sv.version,
                SCHEMA_VERSION
            );
            eprintln!("  {}", t.dim("Update the CLI: brew upgrade rokha · npm i -g @rokha_ai/cli · cargo install rokha-cli"));
            1
        }
        Err(e) => {
            println!("  {}  {} {e}", t.dim("schema  "), t.cross());
            1
        }
    }
}
