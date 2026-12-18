//! The flow of each subcommand. Every session is closed when it ends (even if an error happens midway); errors are returned so the caller decides the exit code.
//!
//! All output goes through `out`; the caller decides where it goes (standard output or a test buffer).

use std::io::{BufRead, Write};

use pinshuo_proto::client::{CandidatePage, PageDirection, PinyinResult};

use crate::client::{pinyin_usable, Client};
use crate::error::CliError;
use crate::format;
use crate::keys;

/// `status`: prints the protocol version, the status of each capability and each backend. Returns [`CliError::Unavailable`] when pinyin is unavailable.
pub async fn status<W: Write>(client: &mut Client, out: &mut W) -> Result<(), CliError> {
    let caps = client.capabilities().await?;
    writeln!(out, "protocol_version={}", caps.protocol_version)?;
    for status in &caps.capabilities {
        writeln!(out, "{}", format::capability_line(status))?;
    }
    for backend in &caps.backends {
        writeln!(out, "{}", format::backend_line(backend))?;
    }
    if pinyin_usable(&caps) {
        Ok(())
    } else {
        Err(CliError::Unavailable("pinyin capability is currently unavailable".to_string()))
    }
}

/// `type`: opens a session, types key by key, prints each step, and finally closes the session.
pub async fn type_pinyin<W: Write>(
    client: &mut Client,
    out: &mut W,
    pinyin: &str,
) -> Result<(), CliError> {
    let keys = validated_keys(pinyin)?;
    let session = client.open_session().await?;
    let outcome = type_steps(client, &session, &keys, out).await.map(|_| ());
    finish(client, &session, outcome).await
}

/// `pick`: types pinyin, then picks the candidate at `index` (index on the page) to commit.
pub async fn pick<W: Write>(
    client: &mut Client,
    out: &mut W,
    pinyin: &str,
    index: u32,
) -> Result<(), CliError> {
    let keys = validated_keys(pinyin)?;
    let session = client.open_session().await?;
    let outcome = pick_steps(client, &session, &keys, index, out).await;
    finish(client, &session, outcome).await
}

/// `session` scripted: type → page to the next page → pick → reset.
pub async fn session_scripted<W: Write>(
    client: &mut Client,
    out: &mut W,
    pinyin: &str,
    index: u32,
) -> Result<(), CliError> {
    let keys = validated_keys(pinyin)?;
    let session = client.open_session().await?;
    let outcome = scripted_steps(client, &session, &keys, index, out).await;
    finish(client, &session, outcome).await
}

/// `session --interactive`: reads commands line by line from `input`, until `quit` or end of input.
///
/// On an error in one line, prints the error (to standard error) and continues with the next line; the first error in the whole run decides the final exit code.
pub async fn session_interactive<W: Write, R: BufRead>(
    client: &mut Client,
    input: R,
    out: &mut W,
) -> Result<(), CliError> {
    let session = client.open_session().await?;
    let outcome = interactive_loop(client, &session, input, out).await;
    finish(client, &session, outcome).await
}

async fn type_steps<W: Write>(
    client: &mut Client,
    session: &str,
    keys: &[u32],
    out: &mut W,
) -> Result<PinyinResult, CliError> {
    let mut last = None;
    for (index, virtual_key) in keys.iter().enumerate() {
        let result = client.key(session, *virtual_key).await?;
        writeln!(
            out,
            "{}",
            format::step_line(index + 1, keys::key_label(*virtual_key), &result)
        )?;
        last = Some(result);
    }
    last.ok_or_else(|| CliError::Usage(keys::KeysError::Empty.message()))
}

async fn pick_steps<W: Write>(
    client: &mut Client,
    session: &str,
    keys: &[u32],
    index: u32,
    out: &mut W,
) -> Result<(), CliError> {
    let typed = type_steps(client, session, keys, out).await?;
    select(client, session, index, typed.page.as_ref(), out)
        .await
        .map(|_| ())
}

async fn scripted_steps<W: Write>(
    client: &mut Client,
    session: &str,
    keys: &[u32],
    index: u32,
    out: &mut W,
) -> Result<(), CliError> {
    let typed = type_steps(client, session, keys, out).await?;
    let page = turn_next(client, session, typed.page, out).await?;
    select(client, session, index, page.as_ref(), out).await?;
    client.reset(session).await?;
    writeln!(out, "action=reset")?;
    Ok(())
}

/// Pages to the next page. With only one page, no request is sent; the reason for skipping is printed and the page does not change.
async fn turn_next<W: Write>(
    client: &mut Client,
    session: &str,
    current: Option<CandidatePage>,
    out: &mut W,
) -> Result<Option<CandidatePage>, CliError> {
    match current {
        Some(page) if page.page_count > 1 => {
            let next = client.page(session, PageDirection::Next).await?;
            writeln!(
                out,
                "action=page direction=next {}",
                format::page_fields(Some(&next))
            )?;
            Ok(Some(next))
        }
        other => {
            writeln!(
                out,
                "action=page skipped=single_page {}",
                format::page_fields(other.as_ref())
            )?;
            Ok(other)
        }
    }
}

/// Picks by index on the page. With no candidates, reports the error locally without sending a request.
async fn select<W: Write>(
    client: &mut Client,
    session: &str,
    index: u32,
    page: Option<&CandidatePage>,
    out: &mut W,
) -> Result<PinyinResult, CliError> {
    let page = page.ok_or_else(|| CliError::Failed("there are no candidates to pick".to_string()))?;
    let result = client.select(session, index, page.snapshot).await?;
    writeln!(
        out,
        "action=pick index={index} {}",
        format::result_fields(&result)
    )?;
    Ok(result)
}

async fn interactive_loop<W: Write, R: BufRead>(
    client: &mut Client,
    session: &str,
    input: R,
    out: &mut W,
) -> Result<(), CliError> {
    let mut page: Option<CandidatePage> = None;
    let mut first_error: Option<CliError> = None;
    for line in input.lines() {
        let line = line?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (word, argument) = match line.split_once(char::is_whitespace) {
            Some((word, rest)) => (word, rest.trim()),
            None => (line, ""),
        };
        if word == "quit" || word == "exit" {
            break;
        }
        let step = interactive_step(client, session, word, argument, &mut page, out).await;
        if let Err(err) = step {
            eprintln!("pinshuo-cli: {}", err.message());
            first_error.get_or_insert(err);
        }
        out.flush()?;
    }
    match first_error {
        None => Ok(()),
        Some(err) => Err(err),
    }
}

async fn interactive_step<W: Write>(
    client: &mut Client,
    session: &str,
    word: &str,
    argument: &str,
    page: &mut Option<CandidatePage>,
    out: &mut W,
) -> Result<(), CliError> {
    match word {
        "type" => {
            let keys = validated_keys(argument)?;
            let last = type_steps(client, session, &keys, out).await?;
            *page = last.page;
        }
        "next" | "prev" => {
            let direction = if word == "next" {
                PageDirection::Next
            } else {
                PageDirection::Previous
            };
            let turned = client.page(session, direction).await?;
            writeln!(
                out,
                "action=page direction={word} {}",
                format::page_fields(Some(&turned))
            )?;
            *page = Some(turned);
        }
        "pick" => {
            let index = argument
                .parse::<u32>()
                .map_err(|_| CliError::Usage("pick needs an index on the page, starting from 0".to_string()))?;
            let result = select(client, session, index, page.as_ref(), out).await?;
            *page = result.page;
        }
        "reset" => {
            client.reset(session).await?;
            writeln!(out, "action=reset")?;
            *page = None;
        }
        _ => {
            return Err(CliError::Usage(
                "unknown command, available: type, next, prev, pick, reset, quit".to_string(),
            ))
        }
    }
    Ok(())
}

/// Checks the pinyin first, then the caller opens the session, so argument errors can be reported without a Gateway.
fn validated_keys(pinyin: &str) -> Result<Vec<u32>, CliError> {
    keys::virtual_keys(pinyin).map_err(|err| CliError::Usage(err.message()))
}

/// Closes the session. If the operation failed, its own error is reported first.
async fn finish(
    client: &mut Client,
    session: &str,
    outcome: Result<(), CliError>,
) -> Result<(), CliError> {
    let closed = client.close_session(session).await;
    outcome.and(closed)
}
