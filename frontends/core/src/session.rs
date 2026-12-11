//! 一个输入上下文在 Gateway 上的会话:会话 ID 的打开、遗忘和关闭。对应完整版的 `gateway-session.*`(去掉了共用和语音的部分)。
//!
//! 一个输入上下文一个会话,由控制器持有。会话 ID 由 Gateway 分配,前端只原样回传。
//! Gateway 认不得这个 ID(`UNKNOWN_SESSION`,例如 Gateway 重启过)时,调用 [`Session::forget`] 忘掉它,下一次按键重新打开。
//!
//! 线程:只在框架的主线程上使用(`RefCell`,不是 `Send`)。

use std::cell::RefCell;
use std::rc::Rc;

use crate::client::Client;
use crate::types::CallFailure;

pub struct Session {
    client: Rc<Client>,
    /// `None` 表示没有打开的会话。
    id: RefCell<Option<String>>,
}

impl Session {
    pub fn new(client: Rc<Client>) -> Self {
        Self { client, id: RefCell::new(None) }
    }

    /// 当前会话 ID;没有会话时为 `None`。
    pub fn id(&self) -> Option<String> {
        self.id.borrow().clone()
    }

    /// 还没有会话就打开一个,返回会话 ID。已有会话时不发请求。
    pub fn ensure_open(&self) -> Result<String, CallFailure> {
        if let Some(id) = self.id() {
            return Ok(id);
        }
        let id = self.client.open_session()?;
        *self.id.borrow_mut() = Some(id.clone());
        Ok(id)
    }

    /// 只忘掉会话 ID,不发请求。下一次 [`Session::ensure_open`] 会重新打开。
    pub fn forget(&self) {
        self.id.borrow_mut().take();
    }

    /// 关闭会话并忘掉 ID。没有会话时什么也不做。即使关闭请求失败,本地 ID 也会清掉。
    pub fn close(&self) -> Result<(), CallFailure> {
        let Some(id) = self.id.borrow_mut().take() else {
            return Ok(());
        };
        self.client.close_session(&id)
    }
}
