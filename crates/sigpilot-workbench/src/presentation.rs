use serde::{Deserialize, Serialize};
use sigpilot_analysis::ExactU64;

use crate::{synchronize, CaptureRef, Result, WorkbenchError, WorkbenchEvent, WorkbenchService};

pub const MAX_PRESENTATION_REQUEST_BYTES: usize = 192 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapturePresentation {
    pub name: String,
    pub notes: String,
    pub layout: PresentationLayout,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresentationLayout {
    pub labels: Vec<String>,
    pub order: Vec<u8>,
    pub heights: Vec<f64>,
    pub hidden: Vec<bool>,
    pub manual: bool,
    pub analog_channels: Vec<AnalogPresentation>,
    pub analog_sample_rate_hz: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AnalogPresentation {
    pub enabled: bool,
    pub height: f64,
    pub label: String,
    pub offset_volts: f64,
    pub range_volts: f64,
    pub unit: String,
    pub view_offset_volts: f64,
    pub view_range_volts: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresentationStatus {
    pub revision: ExactU64,
    pub value: CapturePresentation,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SetPresentationRequest {
    pub capture: CaptureRef,
    pub expected_revision: ExactU64,
    pub value: CapturePresentation,
}

impl WorkbenchService {
    pub fn set_presentation(&self, request: SetPresentationRequest) -> Result<PresentationStatus> {
        request.value.validate()?;
        let session = self.existing_session(&request.capture.session_id)?;
        let lease = self.lease(&session, &request.capture)?;
        let status = {
            let mut document = session.document.lock();
            synchronize(&mut document, lease.snapshot().capture_generation);
            if let Some(current) = &document.presentation {
                if current.value == request.value {
                    return Ok(current.clone());
                }
            }
            let revision = document
                .presentation
                .as_ref()
                .map_or(0, |current| current.revision.0);
            if request.expected_revision.0 != revision {
                return Err(WorkbenchError::PresentationVersionConflict(revision));
            }
            let status = PresentationStatus {
                revision: (revision + 1).into(),
                value: request.value,
            };
            document.presentation = Some(status.clone());
            status
        };
        drop(lease);
        self.publish(WorkbenchEvent::PresentationChanged {
            capture: request.capture,
        });
        Ok(status)
    }
}

impl CapturePresentation {
    fn validate(&self) -> Result<()> {
        let layout = &self.layout;
        let mut seen = [false; 32];
        let valid_order = layout.order.iter().all(|&channel| {
            seen.get_mut(usize::from(channel))
                .is_some_and(|slot| !std::mem::replace(slot, true))
        });
        let valid_height = |height: f64| (1.0..=32_768.0).contains(&height);
        if self.name.trim().is_empty()
            || self.name.len() > 512
            || self.notes.len() > 64 * 1024
            || layout.labels.len() > seen.len()
            || layout.labels.iter().any(|label| label.len() > 512)
            || !valid_order
            || layout.hidden.len() > seen.len()
            || layout.heights.len() > seen.len()
            || !layout.heights.iter().copied().all(valid_height)
            || layout.analog_channels.len() > seen.len()
            || layout.analog_sample_rate_hz > u64::from(u32::MAX)
            || layout.analog_channels.iter().any(|channel| {
                !valid_height(channel.height)
                    || channel.label.len() > 512
                    || channel.unit.len() > 32
                    || !channel.offset_volts.is_finite()
                    || !channel.view_offset_volts.is_finite()
                    || !(0.001..=100_000.0).contains(&channel.range_volts)
                    || !(0.001..=100_000.0).contains(&channel.view_range_volts)
            })
        {
            return Err(WorkbenchError::InvalidRequest(
                "Invalid capture name, notes or channel layout".into(),
            ));
        }
        Ok(())
    }
}
