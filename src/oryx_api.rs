//! Oryx's public API, for the layout a board says it was flashed with: its
//! layers' titles, colours and keys, where Keymapp's database does not hold
//! them -- no Keymapp installed, or a board flashed with zapp or from
//! another machine.
//!
//! OPT-IN, AND WHAT IT SENDS. Nothing is asked unless JAYOS_MOONLANDER_ORYX
//! is set to 1, true, yes or on, or `--oryx` is given: JayOS sets it when
//! its own setting is on. What is sent, to ZSA's `oryx.zsa.io`, is the layout
//! id and revision id the board's USB serial carries (an Oryx build's serial
//! is `<layout>/<revision>`) and the board's geometry, `moonlander` --
//! nothing of the machine's, and the same three values zapp sends to flash
//! the board.
//!
//! THE QUESTION. One POST to `/graphql`, the query zapp-oryx asks with more
//! fields: `layout(hashId, revisionId, geometry) { revision { layers { title
//! position color keys } } }`. Asked for ZSA's own stock layout, Oryx's
//! answer's `data` is `{"layout":{...,"revision":{"layers":[...]}}}`, the
//! document Keymapp's database keeps, so the layers program reads either with
//! one reader. A private layout, or one Oryx does not have, answers a null
//! layout, as far as anyone here has read: no private layout has been asked.
//!
//! CACHED BY REVISION. A revision is never changed once Oryx has made it, so
//! its answer is kept for good, at `$XDG_CACHE_HOME/jayos-moonlander/oryx/
//! <layout>/<revision>.json`, 0600 in directories of 0700. A question that
//! got no layout is kept too, as `<revision>.miss`, for `MISS_UNKNOWN` where
//! Oryx answered without one and `MISS_UNREACHABLE` where it did not answer:
//! the held-Super panel runs `layout` at every show, and a network question
//! each time would make a private layout a wait each time. An id that is not
//! a run of letters and digits is never asked or written, since it names a
//! path.
//!
//! THROUGH CURL. The request is curl's, which every Arch machine has --
//! pacman depends on it -- and which takes the system's certificates and
//! proxy settings, rather than a TLS stack built into this package for one
//! question. The body goes on curl's stdin, so the ids are not in a process
//! list; the answer to a file, bounded at `MAX_ANSWER`; the whole within
//! `ASK_LIMIT`. JAYOS_MOONLANDER_ORYX_URL names another server, for
//! tests/shell/test-layers.sh's fake Oryx, and is the only way plain http is
//! allowed.

use crate::support::{paths, store};
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

/// Oryx's API, as zapp-oryx names it.
pub const ORYX: &str = "https://oryx.zsa.io";

/// How long a question may take, curl's own limit, and the wait for curl
/// a second past it.
const ASK_LIMIT: Duration = Duration::from_secs(6);

/// The largest answer kept. ZSA's stock Moonlander layout is 40 KB.
const MAX_ANSWER: u64 = 8 << 20;

/// How long a question Oryx answered without a layout is not asked again.
pub const MISS_UNKNOWN: Duration = Duration::from_secs(24 * 60 * 60);

/// How long a question Oryx did not answer is not asked again.
pub const MISS_UNREACHABLE: Duration = Duration::from_secs(10 * 60);

const QUERY: &str = "query ($hashId: String!, $revisionId: String!, $geometry: String) { \
    layout(hashId: $hashId, revisionId: $revisionId, geometry: $geometry) { \
    hashId title geometry revision { hashId title createdAt layers { title position color keys } } } }";

/// Whether Oryx may be asked: the flag, or the variable JayOS sets.
pub fn enabled(flag: bool) -> bool {
    flag || std::env::var("JAYOS_MOONLANDER_ORYX").is_ok_and(|v| {
        matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
    })
}

/// Where Oryx is: JAYOS_MOONLANDER_ORYX_URL, a test's server, or Oryx; and
/// whether it was named, which is when plain http is allowed.
pub fn base() -> (String, bool) {
    match std::env::var("JAYOS_MOONLANDER_ORYX_URL") {
        Ok(url) if !url.trim().is_empty() => (url.trim().trim_end_matches('/').to_string(), true),
        _ => (ORYX.to_string(), false),
    }
}

/// `$XDG_CACHE_HOME/jayos-moonlander/oryx`, where XDG_CACHE_HOME is absolute,
/// as the XDG specification says it must be, else under `~/.cache`.
pub fn cache_dir() -> PathBuf {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| paths::home().join(".cache"));
    cache.join("jayos-moonlander").join("oryx")
}

/// A layout or revision id as Oryx makes them: letters and digits, and no
/// longer than any it has been seen to make. Anything else names a path.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// What is asked about one board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub layout: String,
    pub revision: String,
    pub geometry: Option<&'static str>,
}

/// Why there is no document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Miss {
    /// Oryx answered, without the layout: a private one, or one it does not
    /// have.
    Unknown(String),
    /// Oryx did not answer.
    Unreachable(String),
}

impl Miss {
    pub fn words(&self) -> &str {
        match self {
            Miss::Unknown(why) | Miss::Unreachable(why) => why,
        }
    }

    fn kept_for(&self) -> Duration {
        match self {
            Miss::Unknown(_) => MISS_UNKNOWN,
            Miss::Unreachable(_) => MISS_UNREACHABLE,
        }
    }
}

/// The document for `asked`'s revision, `{"layout":{...}}`: kept, or asked
/// of Oryx at `base` and kept. `now` decides whether a kept miss still holds.
pub fn document(
    asked: &Asked,
    cache: &Path,
    base: &str,
    plain_http: bool,
    now: SystemTime,
) -> Result<String, Miss> {
    if !valid_id(&asked.layout) || !valid_id(&asked.revision) {
        return Err(Miss::Unknown("the board's serial is not an Oryx build's".to_string()));
    }
    let dir = cache.join(&asked.layout);
    let kept = dir.join(format!("{}.json", asked.revision));
    let missed = dir.join(format!("{}.miss", asked.revision));
    if let Some(document) = read_kept(&kept) {
        return Ok(document);
    }
    if let Some(miss) = read_miss(&missed, now) {
        return Err(miss);
    }
    match ask(asked, &dir, base, plain_http) {
        Ok(document) => {
            let _ = make_dirs(&dir).and_then(|()| store::write_atomic(&kept, document.as_bytes()));
            Ok(document)
        }
        Err(miss) => {
            let line = match &miss {
                Miss::Unknown(why) => format!("unknown\n{why}\n"),
                Miss::Unreachable(why) => format!("unreachable\n{why}\n"),
            };
            let _ = make_dirs(&dir).and_then(|()| store::write_atomic(&missed, line.as_bytes()));
            Err(miss)
        }
    }
}

/// The cache's directories, each 0700: the layout ids in it say which
/// layouts this account uses.
fn make_dirs(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

/// A kept document, where it is one: a file of the layout's shape.
fn read_kept(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_ANSWER {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    layout_of(&text).map(|_| text)
}

/// A kept miss that still holds at `now`, by its file's age and its kind.
fn read_miss(path: &Path, now: SystemTime) -> Option<Miss> {
    let meta = fs::metadata(path).ok()?;
    let age = now.duration_since(meta.modified().ok()?).unwrap_or(Duration::ZERO);
    let mut text = String::new();
    fs::File::open(path).ok()?.take(4096).read_to_string(&mut text).ok()?;
    let mut lines = text.lines();
    let kind = lines.next()?;
    let why = lines.next().unwrap_or("").to_string();
    let miss = match kind {
        "unknown" => Miss::Unknown(why),
        "unreachable" => Miss::Unreachable(why),
        _ => return None,
    };
    (age < miss.kept_for()).then_some(miss)
}

/// The document out of a text, `{"layout":{...}}` with layers under
/// `layout.revision`, or None.
fn layout_of(text: &str) -> Option<serde_json::Value> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let layers = value.get("layout")?.get("revision")?.get("layers")?.as_array()?;
    (!layers.is_empty()).then_some(value)
}

/// The request's body.
pub fn body(asked: &Asked) -> String {
    serde_json::json!({
        "query": QUERY,
        "variables": {"hashId": asked.layout, "revisionId": asked.revision, "geometry": asked.geometry},
    })
    .to_string()
}

/// Oryx's answer's document, or why there is none.
pub fn answer_document(answer: &str, asked: &Asked) -> Result<String, Miss> {
    let value: serde_json::Value = serde_json::from_str(answer).map_err(|_| {
        Miss::Unreachable("Oryx answered with something that is not JSON".to_string())
    })?;
    let layout = value.get("data").and_then(|d| d.get("layout")).filter(|l| !l.is_null());
    let Some(layout) = layout else {
        return Err(Miss::Unknown(format!(
            "Oryx has no public layout {} at revision {}",
            asked.layout, asked.revision
        )));
    };
    let document = serde_json::json!({ "layout": layout }).to_string();
    layout_of(&document).map(|_| document).ok_or_else(|| {
        Miss::Unknown(format!(
            "Oryx's layout {} has no layers at revision {}",
            asked.layout, asked.revision
        ))
    })
}

/// One question to Oryx, through curl, the answer written beside the cache's
/// files and read back from there.
fn ask(asked: &Asked, dir: &Path, base: &str, plain_http: bool) -> Result<String, Miss> {
    make_dirs(dir)
        .map_err(|e| Miss::Unreachable(format!("could not make {}: {e}", dir.display())))?;
    let part = dir.join(format!(".{}.{}.part", asked.revision, std::process::id()));
    let _ = fs::remove_file(&part);
    let result =
        run_curl(&body(asked), &part, &format!("{base}/graphql"), plain_http).and_then(|()| {
            let meta = fs::metadata(&part)
                .map_err(|e| Miss::Unreachable(format!("no answer written: {e}")))?;
            if meta.len() > MAX_ANSWER {
                return Err(Miss::Unreachable(format!(
                    "Oryx's answer ran past {MAX_ANSWER} bytes"
                )));
            }
            let text = fs::read_to_string(&part)
                .map_err(|e| Miss::Unreachable(format!("could not read the answer: {e}")))?;
            answer_document(&text, asked)
        });
    let _ = fs::remove_file(&part);
    result
}

/// curl, its body on stdin and its answer to `out`, given up after the
/// limit. Plain http only where the server was named for a test.
fn run_curl(body: &str, out: &Path, url: &str, plain_http: bool) -> Result<(), Miss> {
    let protocols = if plain_http { "=https,http" } else { "=https" };
    let seconds = ASK_LIMIT.as_secs().to_string();
    let mut child = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--fail",
            "--proto",
            protocols,
            "--proto-redir",
            protocols,
        ])
        .args(["--max-time", &seconds, "--max-filesize", &MAX_ANSWER.to_string()])
        .args(["--header", "Content-Type: application/json", "--data-binary", "@-", "--output"])
        .arg(out)
        .arg(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => Miss::Unreachable("curl is not installed".to_string()),
            _ => Miss::Unreachable(format!("could not run curl: {e}")),
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(body.as_bytes());
    }
    let deadline = Instant::now() + ASK_LIMIT + Duration::from_secs(1);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Miss::Unreachable("Oryx did not answer in time".to_string()));
            }
        }
    };
    if status.success() {
        return Ok(());
    }
    let mut said = String::new();
    if let Some(stderr) = child.stderr.take() {
        let _ = stderr.take(4096).read_to_string(&mut said);
    }
    let said = said.lines().next().unwrap_or("").trim();
    Err(Miss::Unreachable(format!(
        "could not reach Oryx: {}",
        if said.is_empty() { "curl failed" } else { said }
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("qs-moonlander-oryx-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn asked(layout: &str, revision: &str) -> Asked {
        Asked { layout: layout.into(), revision: revision.into(), geometry: Some("moonlander") }
    }

    const ANSWER: &str = r#"{"data":{"layout":{"hashId":"xbJpL","title":"T","geometry":"moonlander","revision":{"hashId":"n3wR3v","title":"x","createdAt":"2026-12-01 10:00:00 UTC","layers":[{"title":"Home","position":0,"color":null,"keys":[]}]}}}}"#;

    #[test]
    fn ids_that_could_name_a_path_are_never_ids() {
        for good in ["xbJpL", "x9m4dK", "Q", &"a".repeat(32)] {
            assert!(valid_id(good), "{good}");
        }
        for bad in ["", "..", "../etc", "a/b", "a b", "x9m4dK\n", &"a".repeat(33), "défaut"] {
            assert!(!valid_id(bad), "{bad:?}");
        }
        let dir = tmpdir("ids");
        let miss = document(&asked("..", "x"), &dir, "http://127.0.0.1:9", true, SystemTime::now());
        assert!(matches!(miss, Err(Miss::Unknown(_))));
        assert!(fs::read_dir(&dir).unwrap().next().is_none(), "nothing written for it");
    }

    #[test]
    fn the_body_carries_the_three_ids_and_nothing_else_of_the_machines() {
        let body: serde_json::Value =
            serde_json::from_str(&body(&asked("xbJpL", "n3wR3v"))).unwrap();
        assert_eq!(
            body["variables"],
            serde_json::json!({"hashId": "xbJpL", "revisionId": "n3wR3v", "geometry": "moonlander"})
        );
        assert!(body["query"].as_str().unwrap().contains("layers { title position color keys }"));
        assert_eq!(body.as_object().unwrap().len(), 2);
    }

    #[test]
    fn an_answer_is_its_layout_and_a_null_one_is_unknown() {
        let document = answer_document(ANSWER, &asked("xbJpL", "n3wR3v")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&document).unwrap();
        assert_eq!(value["layout"]["revision"]["layers"][0]["title"], "Home");
        assert!(value.get("data").is_none(), "the document is the layout, as Keymapp keeps it");
        let none = answer_document(r#"{"data":{"layout":null}}"#, &asked("pr1vT", "r3v1s1"));
        assert_eq!(
            none,
            Err(Miss::Unknown("Oryx has no public layout pr1vT at revision r3v1s1".into()))
        );
        let errors =
            answer_document(r#"{"errors":[{"message":"nope"}],"data":null}"#, &asked("a", "b"));
        assert!(matches!(errors, Err(Miss::Unknown(_))));
        let empty =
            answer_document(r#"{"data":{"layout":{"revision":{"layers":[]}}}}"#, &asked("a", "b"));
        assert!(matches!(empty, Err(Miss::Unknown(_))));
        assert!(matches!(answer_document("<html>", &asked("a", "b")), Err(Miss::Unreachable(_))));
    }

    #[test]
    fn a_kept_document_is_read_without_asking() {
        let cache = tmpdir("kept");
        let document = answer_document(ANSWER, &asked("xbJpL", "n3wR3v")).unwrap();
        fs::create_dir_all(cache.join("xbJpL")).unwrap();
        fs::write(cache.join("xbJpL/n3wR3v.json"), &document).unwrap();
        // A server that is not there: the cache answers first.
        let found = document_at(&cache, "xbJpL", "n3wR3v");
        assert_eq!(found, Ok(document));
        // A kept file that is not a layout is no document, and is asked again.
        fs::write(cache.join("xbJpL/n3wR3v.json"), "{}").unwrap();
        assert!(matches!(document_at(&cache, "xbJpL", "n3wR3v"), Err(Miss::Unreachable(_))));
    }

    /// `document` against a port nothing listens on.
    fn document_at(cache: &Path, layout: &str, revision: &str) -> Result<String, Miss> {
        document(&asked(layout, revision), cache, "http://127.0.0.1:9", true, SystemTime::now())
    }

    #[test]
    fn a_miss_is_kept_as_long_as_its_kind_says() {
        let cache = tmpdir("miss");
        let dir = cache.join("pr1vT");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("r3v1s1.miss"),
            "unknown\nOryx has no public layout pr1vT at revision r3v1s1\n",
        )
        .unwrap();
        let now = SystemTime::now();
        assert_eq!(
            read_miss(&dir.join("r3v1s1.miss"), now),
            Some(Miss::Unknown("Oryx has no public layout pr1vT at revision r3v1s1".into()))
        );
        assert_eq!(
            read_miss(&dir.join("r3v1s1.miss"), now + MISS_UNKNOWN),
            None,
            "and asked again after"
        );
        fs::write(dir.join("r3v1s1.miss"), "unreachable\ncould not reach Oryx\n").unwrap();
        // Its age from when it was written, which is after `now` above.
        let now = fs::metadata(dir.join("r3v1s1.miss")).unwrap().modified().unwrap();
        assert!(read_miss(&dir.join("r3v1s1.miss"), now + MISS_UNREACHABLE / 2).is_some());
        assert_eq!(read_miss(&dir.join("r3v1s1.miss"), now + MISS_UNREACHABLE), None);
        fs::write(dir.join("r3v1s1.miss"), "something else\n").unwrap();
        assert_eq!(read_miss(&dir.join("r3v1s1.miss"), now), None);
    }

    #[test]
    fn the_cache_follows_xdg_and_the_opt_in_reads_its_words() {
        assert!(cache_dir().ends_with("jayos-moonlander/oryx"));
        assert!(enabled(true));
    }
}
