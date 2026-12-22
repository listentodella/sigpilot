mod protocol_marker;
pub use protocol_marker::ProtocolMarkerKind;
mod memory;
pub use memory::release_unused_memory;
pub mod capture;
/// Concurrent bulk-IN transfers for devices with small endpoint buffering.
#[cfg(feature = "rusb-transport")]
pub mod bulk_in_pool;
pub mod decode;
pub mod decoder_backend;
pub mod device;
pub mod env;
pub mod error;
pub mod hla_backend;
pub mod fake;
pub mod models;
pub mod performance;
pub mod protocol;
pub mod protocol_trigger;
pub mod pxview_profile;
pub mod transport;

#[cfg(feature = "rusb-transport")]
pub mod kingst_la2016;
#[cfg(feature = "rusb-transport")]
pub mod rusb_backend;
#[cfg(feature = "rusb-transport")]
pub mod saleae_logic_pro;

pub use capture::{
    align_cross_sample_count, build_capture_register_script,
    build_capture_register_script_for_channels, build_pxview_pwm0_register_script,
    capture_channel_mask, capture_profile_from_settings, decode_cross_data,
    decode_cross_data_to_physical_channels, decode_cross_data_with_map, enabled_channel_mask,
    generate_sample_words, generate_sample_words_with_count, gpio_timing_for_samplerate,
    pxview_capture_transfer_size, pxview_cross_raw_byte_count, pxview_trigger_position,
    resolve_enabled_channels, sample_count_from_duration, sample_count_from_settings,
    supported_samplerates, unitsize_for_channel_count, CaptureProfile, DemoAnalyzerSettings,
    RegisterWrite,
};
pub use decode::{
    decode_analyzer, decode_i2c, decode_spi, decode_uart, AnalyzerDecodeSettings,
    DecodedChannelValue, DecodedFrame, DecodedFrameField, DecodedFrameRichDetail,
    DecodedProtocolMarker, I2cDecodeSettings, NativeDecodeSettings, NativeOptionValue,
    SpiDecodeSettings, UartDecodeSettings, UartParity, UartStopBits,
};
pub use decoder_backend::{
    specialize_protocol_markers, DecoderAnnotation, DecoderAnnotationKind, DecoderBackend,
    DecoderBackendInfo, DecoderBackendIsolation, DecoderBackendKind, DecoderDiagnostic,
    DecoderField, DecoderFieldValue, DecoderMarker, DecoderOutput, DecoderOutputFrame,
    LegacyRustDecoder, SaleaeAsyncDecodeStep, SaleaeNativeDecoder, SigrokDecoderCatalog,
    SigrokDecoderCatalogItem, SigrokDecoderChannel, SigrokDecoderOption, SigrokNativeDecoder,
};
pub use device::{DeviceDescriptor, DeviceDriver, DeviceRegistry, DriverIsolation};
pub use error::{CoreError, Result};
pub use env::{
    current_exe_ancestors, is_running_from_workspace, primary_user_data_dir, product_env,
    product_env_string, user_data_dirs, ENV_PREFIX, LEGACY_ENV_PREFIX,
};
pub use fake::FakeBackend;
pub use models::{
    Bitstreams, CaptureData, CaptureMetadata, CaptureMode, CaptureProgress, CaptureSettings,
    CaptureTriggerKind, CaptureTriggerMetadata, DeviceInfo, DeviceKind, DiagnosticEvent,
    DiagnosticLevel, ExportFormat, ExternalTriggerMode, HardwareCaptureCapabilities,
    HardwareChannelModeInfo, PwmConfiguration, PwmSettings, SparseCaptureData, SparseCaptureView,
    DigitalChannelWindow,
    SparseDigitalChannel, SparseDigitalChannelView, WaveformSource,
};
pub use performance::{record_performance_event, PerformanceCapture, PerformanceEvent};
pub use pxview_profile::{
    generic_logic_capture_capabilities, pxlogic_capture_capabilities_from_profile,
    resolve_pxlogic_capture_plan, resolve_pxlogic_device_profile, PxUsbSpeed, PxlogicCapturePlan,
    PxlogicChannelMode, PxlogicChannelModeId, PxlogicDeviceProfile,
};
pub use transport::{CaptureBackend, CaptureCancel};

#[cfg(feature = "rusb-transport")]
pub use rusb_backend::RusbBackend;
