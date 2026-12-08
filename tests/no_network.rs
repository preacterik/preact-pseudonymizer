//! The tool must never be able to reach a network: no networking crate in
//! its dependency tree (as cargo resolves it) and no socket code in its source.

use std::collections::BTreeSet;

const NETWORK_CRATES: &[&str] = &[
    "reqwest",
    "hyper",
    "h2",
    "h3",
    "ureq",
    "curl",
    "isahc",
    "surf",
    "attohttpc",
    "tokio",
    "mio",
    "socket2",
    "async-std",
    "rustls",
    "native-tls",
    "openssl",
    "tungstenite",
    "quinn",
    "trust-dns-resolver",
    "hickory-resolver",
    "web-sys",
    "wasm-bindgen",
    "js-sys",
    "tracing-subscriber",
    "sentry",
    "opentelemetry",
];

/// The crates the tool is actually built from, for one target and feature
/// set (`cargo tree`, which resolves target-specific dependencies and
/// features, unlike Cargo.lock).
fn built_from(args: &[&str]) -> BTreeSet<String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = std::process::Command::new(cargo)
        .args([
            "tree",
            "--offline",
            "-p",
            "cdq-pseudonym",
            "-e",
            "normal",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run cargo tree");
    assert!(
        out.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

#[test]
fn no_networking_crate_in_the_dependency_tree() {
    for args in [
        // The command, on this machine's platform.
        &[][..],
        // The browser build.
        &[
            "--target",
            "wasm32-unknown-unknown",
            "--no-default-features",
        ][..],
    ] {
        let seen = built_from(args);
        assert!(
            seen.len() > 5,
            "dependency tree not found for {args:?}: {seen:?}"
        );
        let bad: Vec<&String> = seen
            .iter()
            .filter(|n| NETWORK_CRATES.contains(&n.as_str()))
            .collect();
        assert!(
            bad.is_empty(),
            "networking crates in the build {args:?}: {bad:?}"
        );
    }
}

#[test]
fn no_socket_code_in_the_source() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for needle in [
            "std::net",
            "TcpStream",
            "UdpSocket",
            "TcpListener",
            "std::process::Command",
        ] {
            assert!(!text.contains(needle), "{} uses {needle}", path.display());
        }
    }
    let page =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/web/index.html")).unwrap();
    for needle in [
        "fetch(",
        "XMLHttpRequest",
        "WebSocket",
        "sendBeacon",
        "EventSource",
        "<script src=\"http",
        "import(\"http",
    ] {
        assert!(!page.contains(needle), "web/index.html uses {needle}");
    }
}
