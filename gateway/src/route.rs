//! 路由表与能力状态的计算。
//!
//! [`compute`] 和 [`capability_status`] 是纯函数:输入是每个后端最近一次的登记和观测,
//! 输出是对外的状态。规则如下:
//! - 拼音恰好有一个后端声明它,且协议版本兼容:路由到它。状态取该后端的健康;
//!   传输未连上时为不可用,原因是断开的原因。
//! - 两个以上后端声明了拼音:两者都不路由,状态为不可用(声明冲突)。不静默选一个。
//!   mini 只接一个拼音后端,不做多路融合。
//! - 没有后端声明它:若有协议版本不兼容的后端声明了它,原因是协议不兼容;若还有后端未确认能力,
//!   原因取那个后端的连接情况;否则为未登记。
// 连接标识(Link)、读深声明等由 M4 的前端会话使用,M3 先不报未使用。
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use pinshuo_proto::engine::engine_service_client::EngineServiceClient;
use pinshuo_proto::engine::{GetCapabilitiesResponse, ProtocolVersion};
use pinshuo_proto::{Issue, ENGINE_PROTOCOL_MAJOR};
use tokio::sync::Notify;
use tonic::transport::Channel;

use crate::backend::Failure;
use crate::config::BackendConfig;
use crate::status::{BackendStatus, Capability, CapabilityStatus, ServiceState, Snapshot, StatusReason};

/// 后端在能力发现时声明的内容。
#[derive(Debug, Clone)]
pub(crate) struct Declaration {
    pub engine_id: String,
    /// 后端自报的版本(自由格式),只用于显示和排查。
    pub engine_version: String,
    pub protocol_version: u32,
    pub protocol_minor: u32,
    /// 后端声明的标签和注解,原样保留(包括 Gateway 不认识的键)。
    pub labels: BTreeMap<String, String>,
    pub annotations: BTreeMap<String, String>,
    pub capabilities: BTreeSet<Capability>,
    /// 后端声明接受读深(PinyinCandidates)。
    pub supports_candidate_depth: bool,
}

impl Declaration {
    /// 按规范检查声明,返回问题(只用于日志)。
    pub fn issues(&self) -> Vec<Issue> {
        let mut response = GetCapabilitiesResponse::new(self.engine_id.clone());
        response.protocol = Some(ProtocolVersion {
            major: self.protocol_version,
            minor: self.protocol_minor,
        });
        response.engine_version = self.engine_version.clone();
        response.labels = self.labels.clone().into_iter().collect();
        response.annotations = self.annotations.clone().into_iter().collect();
        response.validate()
    }

    pub fn compatible(&self) -> bool {
        self.protocol_version == ENGINE_PROTOCOL_MAJOR
    }

    pub fn declares(&self, capability: Capability) -> bool {
        self.capabilities.contains(&capability)
    }
}

/// 后端最近一次健康检查的结果(已映射成对外的状态)。
#[derive(Debug, Clone)]
pub(crate) struct Observed {
    pub state: ServiceState,
    pub reason: StatusReason,
    pub detail: String,
}

/// 登记表里的一个后端。
pub(crate) struct Slot {
    pub id: String,
    pub address: String,
    /// 已连上并完成能力发现时为 `Some`;断开后为 `None`。
    pub client: Option<EngineServiceClient<Channel>>,
    /// 连接代数:每建立一次新连接加一。句柄只对创建时的那一代生效,
    /// 避免旧句柄的失败误伤已经重连的后端。
    pub generation: u64,
    /// 本次连接专用的唤醒信号。断开后换新的,旧连接遗留的唤醒不会影响下一次连接。
    pub wake: Arc<Notify>,
    /// 最近一次成功发现的声明。断开后保留。
    pub declaration: Option<Declaration>,
    /// 连上后最近一次健康检查的结果。
    pub health: Option<Observed>,
    /// 没有连上时的原因。
    pub down: Failure,
}

impl Slot {
    pub fn new(config: &BackendConfig) -> Self {
        Self {
            id: config.id.clone(),
            address: config.address.to_string(),
            client: None,
            generation: 0,
            wake: Arc::new(Notify::new()),
            declaration: None,
            health: None,
            down: Failure::new(StatusReason::Starting, "正在连接后端"),
        }
    }

    /// 声明了该能力、协议版本兼容:参与路由和冲突判断。
    pub fn declares_usable(&self, capability: Capability) -> bool {
        self.declaration
            .as_ref()
            .is_some_and(|d| d.compatible() && d.declares(capability))
    }

    fn incompatible_declares(&self, capability: Capability) -> bool {
        self.declaration
            .as_ref()
            .is_some_and(|d| !d.compatible() && d.declares(capability))
    }
}

/// 计算全部状态。
pub(crate) fn compute(slots: &[Slot]) -> Snapshot {
    Snapshot {
        capabilities: Capability::ALL
            .into_iter()
            .map(|capability| capability_status(capability, slots))
            .collect(),
        backends: slots.iter().map(backend_status).collect(),
    }
}

/// 计算某一种能力的状态和路由。
pub(crate) fn capability_status(capability: Capability, slots: &[Slot]) -> CapabilityStatus {
    let scoped: Vec<&Slot> = slots.iter().collect();
    let declarers: Vec<&Slot> = scoped
        .iter()
        .copied()
        .filter(|slot| slot.declares_usable(capability))
        .collect();

    let (state, reason, detail, route) = match declarers.as_slice() {
        [] => {
            if let Some(slot) = scoped
                .iter()
                .find(|slot| slot.incompatible_declares(capability))
            {
                (
                    ServiceState::Unavailable,
                    StatusReason::ProtocolMismatch,
                    slot.down.detail.clone(),
                    None,
                )
            } else if let Some(slot) = scoped.iter().find(|slot| slot.declaration.is_none()) {
                (
                    ServiceState::Unavailable,
                    slot.down.reason,
                    format!("后端 {} 尚未确认能力:{}", slot.id, slot.down.detail),
                    None,
                )
            } else {
                (
                    ServiceState::Unavailable,
                    StatusReason::NotConfigured,
                    "没有登记声明该能力的后端".to_string(),
                    None,
                )
            }
        }
        [slot] => {
            let (state, reason, detail) = if slot.client.is_none() {
                (
                    ServiceState::Unavailable,
                    slot.down.reason,
                    slot.down.detail.clone(),
                )
            } else {
                observed_or_starting(&slot.health)
            };
            (state, reason, detail, Some(slot.id.clone()))
        }
        many => {
            let ids: Vec<&str> = many.iter().map(|slot| slot.id.as_str()).collect();
            (
                ServiceState::Unavailable,
                StatusReason::Conflict,
                format!(
                    "后端 {} 都声明了该能力,每种能力只能由一个后端提供",
                    ids.join("、")
                ),
                None,
            )
        }
    };

    CapabilityStatus {
        capability,
        state,
        reason,
        detail,
        route,
    }
}

fn backend_status(slot: &Slot) -> BackendStatus {
    let (state, reason, detail) = if slot.client.is_none() {
        (
            ServiceState::Unavailable,
            slot.down.reason,
            slot.down.detail.clone(),
        )
    } else {
        observed_or_starting(&slot.health)
    };
    let declaration = slot.declaration.as_ref();
    BackendStatus {
        id: slot.id.clone(),
        address: slot.address.clone(),
        connected: slot.client.is_some(),
        engine_id: declaration.map(|d| d.engine_id.clone()),
        protocol_version: declaration.map(|d| d.protocol_version),
        protocol_minor: declaration.map(|d| d.protocol_minor),
        engine_version: declaration.map(|d| d.engine_version.clone()),
        labels: declaration.map(|d| d.labels.clone()).unwrap_or_default(),
        annotations: declaration.map(|d| d.annotations.clone()).unwrap_or_default(),
        capabilities: declaration
            .map(|d| d.capabilities.iter().copied().collect())
            .unwrap_or_default(),
        state,
        reason,
        detail,
    }
}

fn observed_or_starting(health: &Option<Observed>) -> (ServiceState, StatusReason, String) {
    match health {
        Some(observed) => (observed.state, observed.reason, observed.detail.clone()),
        None => (
            ServiceState::Unavailable,
            StatusReason::Starting,
            "正在检查健康状态".to_string(),
        ),
    }
}
