//! Stamps `AUOHP_GIT_HASH` with the commit being built, for embedding Run
//! provenance.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    // On a Linux Docker host the bind-mounted tree keeps the host user's uid,
    // which git's ownership check refuses to a container running as root.
    let out = Command::new("git")
        .args(["-c", "safe.directory=*"])
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok().map(|s| s.trim().to_owned())
}

fn git_path(path: &str) -> Option<String> {
    git(&["rev-parse", "--path-format=absolute", "--git-path", path])
}

fn main() {
    let hash = git(&["rev-parse", "HEAD"]).unwrap_or_else(|| {
        println!("cargo::warning=`git rev-parse HEAD` failed; stamping AUOHP_GIT_HASH=unknown");
        "unknown".to_owned()
    });
    println!("cargo::rustc-env=AUOHP_GIT_HASH={hash}");

    // Rerun when HEAD moves: a checkout rewrites HEAD, a commit rewrites the
    // branch ref, and a gc moves refs into packed-refs. A missing path would
    // rerun this script on every build, so only existing ones are watched.
    let branch = git(&["symbolic-ref", "-q", "HEAD"]);
    let watched = [Some("HEAD"), branch.as_deref(), Some("packed-refs")];
    for path in watched.into_iter().flatten().filter_map(git_path) {
        if std::path::Path::new(&path).exists() {
            println!("cargo::rerun-if-changed={path}");
        }
    }
}
