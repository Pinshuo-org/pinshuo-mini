//! 各子命令的流程。每个会话都在结束时关闭(即使中途出错),错误通过返回值交给调用方决定退出码。
//!
//! 输出都经过 `out`,调用方决定写到哪里(标准输出或测试用的缓冲区)。

use std::io::{BufRead, Write};

use pinshuo_proto::client::{CandidatePage, PageDirection, PinyinResult};

use crate::client::{pinyin_usable, Client};
use crate::error::CliError;
use crate::format;
use crate::keys;

/// `status`:打印协议版本、每种能力和每个后端的状态。拼音不可用时返回 [`CliError::Unavailable`]。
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
        Err(CliError::Unavailable("拼音能力当前不可用".to_string()))
    }
}

/// `type`:开会话,逐键输入,打印每步,最后关闭会话。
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

/// `pick`:输入拼音后选第 `index` 个候选(页内下标)上屏。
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

/// `session` 脚本化:输入 → 翻到下一页 → 选词 → 重置。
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

/// `session --interactive`:从 `input` 逐行读命令,直到 `quit` 或输入结束。
///
/// 单行出错时打印错误(到标准错误)并继续读下一行;整个过程中第一个错误决定最终退出码。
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

/// 翻到下一页。只有一页时不发请求,打印跳过的原因,页不变。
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

/// 按页内下标选词。没有候选时在本地报错,不发请求。
async fn select<W: Write>(
    client: &mut Client,
    session: &str,
    index: u32,
    page: Option<&CandidatePage>,
    out: &mut W,
) -> Result<PinyinResult, CliError> {
    let page = page.ok_or_else(|| CliError::Failed("当前没有候选可选".to_string()))?;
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
                .map_err(|_| CliError::Usage("pick 后面要写页内下标,从 0 开始".to_string()))?;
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
                "未知命令,可用 type、next、prev、pick、reset、quit".to_string(),
            ))
        }
    }
    Ok(())
}

/// 先检查拼音,再由调用方开会话,这样参数错误不需要 Gateway 也能报告。
fn validated_keys(pinyin: &str) -> Result<Vec<u32>, CliError> {
    keys::virtual_keys(pinyin).map_err(|err| CliError::Usage(err.message()))
}

/// 关闭会话。操作失败优先报告操作本身的错误。
async fn finish(
    client: &mut Client,
    session: &str,
    outcome: Result<(), CliError>,
) -> Result<(), CliError> {
    let closed = client.close_session(session).await;
    outcome.and(closed)
}
