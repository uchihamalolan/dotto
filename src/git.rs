use anyhow::{Context, Result, bail, ensure};
use std::{
    env,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Command, Stdio},
};

pub fn command(root: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(root)
        .args(["--literal-pathspecs", "-c", "core.autocrlf=false"])
        .env("GIT_OPTIONAL_LOCKS", "0");
    for k in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
    ] {
        c.env_remove(k);
    }
    c
}
pub fn bytes(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = command(root).args(args).output()?;
    ensure!(
        out.status.success(),
        "git {}: {}",
        args[0],
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(out.stdout)
}
pub fn git(root: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8(bytes(root, args)?)?.trim_end().into())
}
pub fn rev(root: &Path, r: &str) -> Result<String> {
    let out = command(root)
        .args(["rev-parse", "--verify", "--quiet", r])
        .output()?;
    match out.status.code() {
        Some(1) => Ok(String::new()),
        Some(0) => Ok(String::from_utf8(out.stdout)?.trim().into()),
        _ => bail!("cannot resolve {r}"),
    }
}
pub fn clone(url: &str, path: &Path, bare: bool) -> Result<()> {
    let mut c = command(&env::current_dir()?);
    if bare {
        c.args(["clone", "--bare"]);
    } else {
        c.arg("clone");
    }
    let o = c.arg("--").arg(url).arg(path).output()?;
    ensure!(
        o.status.success(),
        "clone failed: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    Ok(())
}

/// Check that one branch can fast-forward to the other, including unborn branches.
pub fn ahead(repo: &Path, source: &Path, head: &str, target: &str) -> Result<bool> {
    if head.is_empty() || head == target {
        return Ok(false);
    }
    if target.is_empty() {
        return Ok(true);
    }
    // A dry run fetches into a temporary clone. Only the local repo has unpublished commits.
    let graph = if source != repo && !rev(repo, &format!("{target}^{{commit}}"))?.is_empty() {
        repo
    } else {
        source
    };
    let common =
        git(graph, &["merge-base", head, target]).context("cannot fast-forward repository")?;
    ensure!(
        common == head || common == target,
        "diverged Git history, reconcile repository before syncing"
    );
    Ok(common == target)
}

/// Send one request at a time so neither pipe can fill while we write.
pub fn blobs<'a>(root: &Path, ids: impl ExactSizeIterator<Item = &'a str>) -> Result<Vec<Vec<u8>>> {
    if ids.len() == 0 {
        return Ok(Vec::new());
    }
    let mut child = command(root)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let result = (|| -> Result<Vec<_>> {
        let mut input = child.stdin.take().context("missing git stdin")?;
        let mut output = BufReader::new(child.stdout.take().context("missing git stdout")?);
        ids.map(|id| {
            writeln!(input, "{id}")?;
            read_blob(&mut output, id)
        })
        .collect()
    })();
    // Close both pipes before waiting, including on malformed or truncated output.
    let status = child.wait()?;
    let data = result.context("reading git cat-file --batch")?;
    ensure!(status.success(), "git cat-file failed: {status}");
    Ok(data)
}

fn read_blob(output: &mut impl BufRead, id: &str) -> Result<Vec<u8>> {
    let mut header = String::new();
    output.read_line(&mut header)?;
    let mut fields = header.split_whitespace();
    ensure!(
        fields.next() == Some(id) && fields.next() == Some("blob"),
        "expected Git blob {id}"
    );
    let size: u64 = fields.next().context("missing blob size")?.parse()?;
    ensure!(fields.next().is_none(), "invalid blob header");
    let mut data = Vec::new();
    output.take(size).read_to_end(&mut data)?;
    ensure!(data.len() as u64 == size, "truncated Git blob {id}");
    let mut end = [0];
    output.read_exact(&mut end)?;
    ensure!(end[0] == b'\n', "invalid blob terminator");
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_preserves_binary_and_empty_blobs() -> Result<()> {
        let mut stream = &b"a blob 4\n\0\n\xffx\nb blob 0\n\n"[..];
        assert_eq!(read_blob(&mut stream, "a")?, b"\0\n\xffx");
        assert!(read_blob(&mut stream, "b")?.is_empty());
        assert!(stream.is_empty());
        Ok(())
    }

    #[test]
    fn batch_rejects_invalid_responses() {
        for response in [
            "a missing\n",
            "b blob 0\n\n",
            "a tree 0\n\n",
            "a blob 5\nx",
            "a blob 1\nx!",
            "a blob 0\n",
        ] {
            assert!(read_blob(&mut response.as_bytes(), "a").is_err());
        }
    }
}
