//! Bounded, validated engine resource transfers, independent of IPC responses.
use std::time::Duration;
use tokio::time::Instant;
use weather_renderer_common::EngineClient;
use weather_schema::{GetResourceRequest, GetResourceResponse, ResourceTransferState, RpcKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceBytes {
    pub bytes: Vec<u8>,
    pub content_type: String,
}

fn display_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

const RESOURCE_CHUNK_BYTES: u32 = 512 * 1024;
const MAX_RESOURCE_BYTES: u64 = 8 * 1024 * 1024;
const RESOURCE_TRANSFER_TIMEOUT: Duration = Duration::from_secs(60);
const DEFAULT_RESOURCE_RETRY_MS: u32 = 75;
const MIN_RESOURCE_RETRY_MS: u32 = 10;
const MAX_RESOURCE_RETRY_MS: u32 = 1_000;

pub async fn download_resource(
    client: &EngineClient,
    resource_id: String,
) -> Result<ResourceBytes, String> {
    if resource_id.trim().is_empty() {
        return Err("resource_id 不能为空".to_string());
    }
    let mut assembler = ResourceAssembler::new(resource_id);
    let deadline = Instant::now() + RESOURCE_TRANSFER_TIMEOUT;
    let mut pending_delay = Duration::ZERO;
    loop {
        if Instant::now() >= deadline {
            return Err(format!(
                "资源异步传输等待超过 {} 秒",
                RESOURCE_TRANSFER_TIMEOUT.as_secs()
            ));
        }
        let response: GetResourceResponse = client
            .request(
                RpcKind::GetResource,
                GetResourceRequest {
                    resource_id: assembler.resource_id.clone(),
                    offset: assembler.offset(),
                    max_bytes: RESOURCE_CHUNK_BYTES,
                },
            )
            .await
            .map_err(display_error)?;
        match assembler.push(response)? {
            ResourceProgress::Pending(delay) => {
                pending_delay = if pending_delay.is_zero() {
                    delay
                } else {
                    pending_delay
                        .saturating_mul(2)
                        .max(delay)
                        .min(Duration::from_millis(u64::from(MAX_RESOURCE_RETRY_MS)))
                };
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(format!(
                        "资源异步传输等待超过 {} 秒",
                        RESOURCE_TRANSFER_TIMEOUT.as_secs()
                    ));
                }
                tokio::time::sleep(pending_delay.min(remaining)).await;
            }
            ResourceProgress::Incomplete => pending_delay = Duration::ZERO,
            ResourceProgress::Complete => break,
        }
    }
    assembler.finish()
}

struct ResourceAssembler {
    resource_id: String,
    total_size: Option<u64>,
    content_type: Option<String>,
    bytes: Vec<u8>,
    complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResourceProgress {
    Pending(Duration),
    Incomplete,
    Complete,
}

impl ResourceAssembler {
    fn new(resource_id: String) -> Self {
        Self {
            resource_id,
            total_size: None,
            content_type: None,
            bytes: Vec::new(),
            complete: false,
        }
    }

    fn offset(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn push(&mut self, response: GetResourceResponse) -> Result<ResourceProgress, String> {
        if self.complete {
            return Err("资源已完整接收，不能继续追加分块".to_string());
        }
        if response.resource_id != self.resource_id {
            return Err("资源响应 ID 与请求不一致".to_string());
        }
        let transfer_state = ResourceTransferState::try_from(response.transfer_state)
            .map_err(|_| format!("未知资源传输状态 {}", response.transfer_state))?;
        if transfer_state == ResourceTransferState::Pending {
            if response.complete || !response.data.is_empty() {
                return Err("等待中的资源响应不能包含已完成数据".to_string());
            }
            if response.next_offset != self.offset() {
                return Err("等待中的资源响应改变了分块偏移".to_string());
            }
            let retry_after_ms = if response.retry_after_ms == 0 {
                DEFAULT_RESOURCE_RETRY_MS
            } else {
                response
                    .retry_after_ms
                    .clamp(MIN_RESOURCE_RETRY_MS, MAX_RESOURCE_RETRY_MS)
            };
            return Ok(ResourceProgress::Pending(Duration::from_millis(u64::from(
                retry_after_ms,
            ))));
        }
        if transfer_state != ResourceTransferState::Ready {
            return Err(format!("资源传输尚未就绪：{transfer_state:?}"));
        }
        if response.total_size > MAX_RESOURCE_BYTES {
            return Err(format!(
                "资源大小 {} 字节超过 {} 字节上限",
                response.total_size, MAX_RESOURCE_BYTES
            ));
        }
        if let Some(total_size) = self.total_size {
            if response.total_size != total_size {
                return Err("资源响应总长度在分块间发生变化".to_string());
            }
        } else {
            let capacity = usize::try_from(response.total_size)
                .map_err(|_| "资源总长度无法装入内存".to_string())?;
            self.bytes.reserve(capacity);
            self.total_size = Some(response.total_size);
        }
        if let Some(content_type) = self.content_type.as_deref() {
            if response.content_type != content_type {
                return Err("资源 MIME 类型在分块间发生变化".to_string());
            }
        } else {
            self.content_type = Some(response.content_type.clone());
        }

        let offset = self.offset();
        let data_len =
            u64::try_from(response.data.len()).map_err(|_| "资源分块长度无法表示".to_string())?;
        let expected_next = offset
            .checked_add(data_len)
            .ok_or_else(|| "资源分块偏移溢出".to_string())?;
        if response.next_offset != expected_next {
            return Err(format!(
                "资源分块偏移不连续：期望 {expected_next}，收到 {}",
                response.next_offset
            ));
        }
        if expected_next > response.total_size {
            return Err("资源分块超过声明的总长度".to_string());
        }
        if !response.complete && response.data.is_empty() {
            return Err("资源分块未推进偏移".to_string());
        }
        if response.complete != (expected_next == response.total_size) {
            return Err("资源完成标记与总长度不一致".to_string());
        }
        self.bytes.extend_from_slice(&response.data);
        self.complete = response.complete;
        Ok(if self.complete {
            ResourceProgress::Complete
        } else {
            ResourceProgress::Incomplete
        })
    }

    fn finish(self) -> Result<ResourceBytes, String> {
        if !self.complete {
            return Err("资源响应未完整接收".to_string());
        }
        if self.total_size != Some(self.bytes.len() as u64) {
            return Err("资源实际长度与声明长度不一致".to_string());
        }
        Ok(ResourceBytes {
            bytes: self.bytes,
            content_type: self.content_type.unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn resource_response(
        data: &[u8],
        total_size: u64,
        next_offset: u64,
        complete: bool,
    ) -> GetResourceResponse {
        GetResourceResponse {
            resource_id: "resource-id".to_string(),
            content_type: "image/png".to_string(),
            data: data.to_vec(),
            total_size,
            next_offset,
            complete,
            cache_hit: false,
            transfer_state: ResourceTransferState::Ready as i32,
            retry_after_ms: 0,
        }
    }

    #[test]
    fn resource_assembler_combines_contiguous_chunks() {
        let mut assembler = ResourceAssembler::new("resource-id".to_string());
        assert_eq!(
            assembler
                .push(resource_response(b"abc", 6, 3, false))
                .unwrap(),
            ResourceProgress::Incomplete
        );
        assert_eq!(
            assembler
                .push(resource_response(b"def", 6, 6, true))
                .unwrap(),
            ResourceProgress::Complete
        );
        let result = assembler.finish().unwrap();
        assert_eq!(result.bytes, b"abcdef");
        assert_eq!(result.content_type, "image/png");
    }

    #[test]
    fn resource_assembler_waits_for_pending_responses_without_advancing() {
        let mut assembler = ResourceAssembler::new("resource-id".to_string());
        let mut pending = resource_response(b"", 0, 0, false);
        pending.content_type.clear();
        pending.transfer_state = ResourceTransferState::Pending as i32;
        pending.retry_after_ms = 25;

        assert_eq!(
            assembler.push(pending).unwrap(),
            ResourceProgress::Pending(Duration::from_millis(25))
        );
        assert_eq!(assembler.offset(), 0);
    }

    #[test]
    fn resource_assembler_rejects_unspecified_transfer_state() {
        let mut assembler = ResourceAssembler::new("resource-id".to_string());
        let mut response = resource_response(b"abc", 3, 3, true);
        response.transfer_state = ResourceTransferState::Unspecified as i32;

        assert!(assembler.push(response).is_err());
    }

    #[test]
    fn resource_assembler_rejects_nonadvancing_and_oversized_responses() {
        let mut stalled = ResourceAssembler::new("resource-id".to_string());
        assert!(stalled.push(resource_response(b"", 1, 0, false)).is_err());

        let mut oversized = ResourceAssembler::new("resource-id".to_string());
        assert!(
            oversized
                .push(resource_response(b"", MAX_RESOURCE_BYTES + 1, 0, false,))
                .is_err()
        );
    }
}

#[cfg(test)]
mod validation_tests {
    use super::*;

    fn response() -> GetResourceResponse {
        GetResourceResponse {
            resource_id: "id".into(),
            content_type: "image/png".into(),
            data: b"abc".to_vec(),
            total_size: 6,
            next_offset: 3,
            transfer_state: ResourceTransferState::Ready as i32,
            ..Default::default()
        }
    }

    #[test]
    fn rejects_id_mime_length_offset_and_completion_changes() {
        let mut wrong_id = response();
        wrong_id.resource_id = "other".into();
        assert!(
            ResourceAssembler::new("id".into())
                .push(wrong_id)
                .unwrap_err()
                .contains("ID")
        );
        for corrupt in 0..4 {
            let mut assembler = ResourceAssembler::new("id".into());
            assembler.push(response()).unwrap();
            let mut next = response();
            next.next_offset = 6;
            next.complete = true;
            match corrupt {
                0 => next.content_type = "image/jpeg".into(),
                1 => next.total_size = 7,
                2 => next.next_offset = 5,
                _ => next.complete = false,
            }
            assert!(assembler.push(next).is_err());
        }
        assert!(ResourceAssembler::new("id".into()).finish().is_err());
    }

    #[test]
    fn pending_backoff_is_bounded_and_cannot_carry_or_skip_data() {
        for (requested, expected) in [(0, 75), (1, 10), (9999, 1000)] {
            let mut pending = response();
            pending.data.clear();
            pending.next_offset = 0;
            pending.transfer_state = ResourceTransferState::Pending as i32;
            pending.retry_after_ms = requested;
            assert_eq!(
                ResourceAssembler::new("id".into())
                    .push(pending.clone())
                    .unwrap(),
                ResourceProgress::Pending(Duration::from_millis(expected))
            );
            pending.next_offset = 1;
            assert!(
                ResourceAssembler::new("id".into())
                    .push(pending.clone())
                    .is_err()
            );
            pending.next_offset = 0;
            pending.data.push(1);
            assert!(ResourceAssembler::new("id".into()).push(pending).is_err());
        }
    }
}
