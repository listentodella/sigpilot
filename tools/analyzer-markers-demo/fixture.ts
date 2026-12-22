import type { AnalyzerProtocolMarker } from "../../src/lib/api";

export type MarkerKind = AnalyzerProtocolMarker["kind"];

interface MarkerDescription {
  sdk: string;
  label: string;
  source: "sdk" | "i3c";
  title: string;
  description: string;
  note: string;
}

// Record makes a missing or unsupported API kind a TypeScript error.
export const MARKER_DESCRIPTIONS: Record<MarkerKind, MarkerDescription> = {
  dot: {
    sdk: "Dot", label: "Dot", source: "sdk", title: "采样点",
    description: "小圆点，常用于标出数据采样位置。",
    note: "位置由解码器给出，不必位于波形跳变边沿。使用通道颜色。",
  },
  error_dot: {
    sdk: "ErrorDot", label: "ErrorDot", source: "sdk", title: "错误采样点",
    description: "与 Dot 相同的圆点，使用主题中的错误颜色。",
    note: "通用错误点；I3C SDR 奇偶校验错误现已自动升级为专属的 i3c_parity_error (PAR) 标识。",
  },
  square: {
    sdk: "Square", label: "Square", source: "sdk", title: "方块",
    description: "5 × 5 像素的实心方块，使用通道颜色。",
    note: "Saleae SDK 通用方块；I3C repeated START 现已自动升级为专属的 i3c_restart (Sr) 标识。",
  },
  error_square: {
    sdk: "ErrorSquare", label: "ErrorSquare", source: "sdk", title: "错误方块",
    description: "与 Square 相同的方块，使用错误颜色。",
    note: "例如 SPI 解码器在初始时钟极性不符时输出此标识。",
  },
  up_arrow: {
    sdk: "UpArrow", label: "UpArrow", source: "sdk", title: "上升沿箭头",
    description: "向上的三角箭头，通常标记时钟上升沿采样。",
    note: "SPI 会根据时钟极性与相位选择箭头方向；I2C 与 I3C SCL 使用上升沿箭头。",
  },
  down_arrow: {
    sdk: "DownArrow", label: "DownArrow", source: "sdk", title: "下降沿箭头",
    description: "向下的三角箭头，通常标记时钟下降沿采样。",
    note: "I3C 在 SCL 下降沿（T-bit / HDR-DDR 双沿采样）会使用下降沿箭头。",
  },
  x: {
    sdk: "X", label: "X", source: "sdk", title: "普通叉号",
    description: "两条交叉线，当前 SigPilot 使用通道颜色绘制。",
    note: "不等于错误：SWD 用它表示 turnaround；I3C 的 Hot-Join 与进入 HDR-DDR 已升级为专属 HJ / HDR 标识。",
  },
  error_x: {
    sdk: "ErrorX", label: "ErrorX", source: "sdk", title: "错误叉号",
    description: "与 X 相同的交叉线，使用错误颜色。",
    note: "由解码器显式输出，例如 UART 错误分支；I3C Target Reset 已升级为专属 RST 标识。",
  },
  start: {
    sdk: "Start", label: "Start", source: "sdk", title: "开始",
    description: "7 像素直径的圆点，使用主题中的开始颜色。",
    note: "I2C 与 I3C 用于 SDR START；I3C HDR restart 已升级为专属 HR 标识以区分 SDR START。",
  },
  stop: {
    sdk: "Stop", label: "Stop", source: "sdk", title: "结束",
    description: "7 × 7 像素的实心方块，使用主题中的结束颜色。",
    note: "I2C 与 I3C 用于 SDR STOP；I3C HDR exit 已升级为专属 HX 标识以区分 SDR STOP。",
  },
  one: {
    sdk: "One", label: "One", source: "sdk", title: "方框内的 1",
    description: "13 × 13 像素的圆角方框，内部绘制数字 1。",
    note: "表示线上的高电平比特 1（例如 I3C HDR-DDR 数据位）；IBI 接受现已改用专属 i3c_ibi_ack (IBI) 标识。",
  },
  zero: {
    sdk: "Zero", label: "Zero", source: "sdk", title: "方框内的 0",
    description: "与 One 相同的圆角方框，内部绘制数字 0。",
    note: "表示线上的低电平比特 0（例如 I3C HDR-DDR 数据位）；IBI 拒绝现已改用专属 i3c_ibi_nack (IBI×) 标识。",
  },
  i3c_restart: {
    sdk: "Square", label: "Sr", source: "i3c", title: "I3C Repeated START",
    description: "17 × 13 像素圆角徽章，内部绘制 Sr，使用主题中的开始颜色。",
    note: "由 I3C 解码器的 restart 帧与 Square 标识自动升级而来，优先保留显示，与普通 START 圆点清晰区分。",
  },
  i3c_ibi_ack: {
    sdk: "One", label: "IBI", source: "i3c", title: "I3C IBI Accepted (ACK)",
    description: "21 × 13 像素圆角徽章，内部绘制 IBI，使用主题中的开始颜色。",
    note: "由 I3C 解码器的 IBI 接受帧（ACK）自动升级而来，替代借用的 One 方框，不再与线上电平 1 混淆。",
  },
  i3c_ibi_nack: {
    sdk: "Zero", label: "IBI×", source: "i3c", title: "I3C IBI Refused (NACK)",
    description: "25 × 13 像素圆角徽章，内部绘制 IBI×，使用主题中的警告/结束颜色。",
    note: "由 I3C 解码器的 IBI 拒绝帧（NACK）自动升级而来，替代借用的 Zero 方框，直观标出被拒绝的中断请求。",
  },
  i3c_hot_join: {
    sdk: "X", label: "HJ", source: "i3c", title: "I3C Hot-Join",
    description: "17 × 13 像素圆角徽章，内部绘制 HJ，使用通道颜色。",
    note: "对应 I3C 保留地址 7'h02 W 的 Hot-Join 请求，由 hot_join 帧自动升级而来。",
  },
  i3c_hdr_enter: {
    sdk: "X", label: "HDR", source: "i3c", title: "I3C Enter HDR-DDR",
    description: "23 × 13 像素圆角徽章，内部绘制 HDR，使用通道颜色。",
    note: "对应 ENTHDR0 (CCC 0x20) 切入 HDR-DDR 模式事件，与 Hot-Join 及 SWD turnaround 彻底区分。",
  },
  i3c_hdr_restart: {
    sdk: "Start", label: "HR", source: "i3c", title: "I3C HDR Restart",
    description: "18 × 13 像素圆角徽章，内部绘制 HR，使用主题中的开始颜色。",
    note: "对应 HDR Restart 图样，由 hdr_restart 帧自动升级而来，不与普通 SDR START 混用。",
  },
  i3c_hdr_exit: {
    sdk: "Stop", label: "HX", source: "i3c", title: "I3C HDR Exit",
    description: "18 × 13 像素圆角徽章，内部绘制 HX，使用主题中的结束颜色。",
    note: "对应 HDR Exit 图样，由 hdr_exit 帧自动升级而来，不与普通 SDR STOP 混用。",
  },
  i3c_target_reset: {
    sdk: "ErrorX", label: "RST", source: "i3c", title: "I3C Target Reset",
    description: "22 × 13 像素圆角徽章，内部绘制 RST，使用主题中的错误颜色。",
    note: "对应 I3C Target Reset 图样，由 target_reset 帧自动升级而来，始终以高优先级置顶绘制。",
  },
  i3c_parity_error: {
    sdk: "ErrorDot", label: "PAR", source: "i3c", title: "I3C SDR Parity Error",
    description: "22 × 13 像素圆角徽章，内部绘制 PAR，使用主题中的错误颜色。",
    note: "对应 I3C SDR 写数据或 CCC 第 9 位奇校验错误，不再与普通错误圆点混淆。",
  },
  i3c_tbit_0: {
    sdk: "Zero", label: "T0", source: "i3c", title: "I3C SDR Write T-bit = 0",
    description: "17 × 13 像素圆角徽章，内部绘制 T0，使用通道颜色。",
    note: "对应 I3C SDR 写数据或 CCC 第 9 位奇校验通过且 T-bit 为低电平（0）；缩小视图时自动隐藏，放大时清晰可见。",
  },
  i3c_tbit_1: {
    sdk: "One", label: "T1", source: "i3c", title: "I3C SDR Write T-bit = 1",
    description: "17 × 13 像素圆角徽章，内部绘制 T1，使用通道颜色。",
    note: "对应 I3C SDR 写数据或 CCC 第 9 位奇校验通过且 T-bit 为高电平（1）；缩小视图时自动隐藏，放大时清晰可见。",
  },
  i3c_tbit_continue: {
    sdk: "Dot", label: "T:C", source: "i3c", title: "I3C SDR Read T-bit Continue",
    description: "20 × 13 像素圆角徽章，内部绘制 T:C，使用主题中的开始颜色。",
    note: "对应 I3C SDR 读数据或 IBI 负载第 9 位 T-bit：Target 在 SCL 上升沿与下降沿均保持高电平，表示还有后续字节。",
  },
  i3c_tbit_end: {
    sdk: "Square", label: "T:E", source: "i3c", title: "I3C SDR Read T-bit End-of-Data",
    description: "19 × 13 像素圆角徽章，内部绘制 T:E，使用主题中的警告/结束颜色。",
    note: "对应 I3C SDR 读数据或 IBI 负载第 9 位 T-bit：Target 在 SCL 上升沿将 SDA 拉低，表示主动结束本次读传输。",
  },
  i3c_tbit_abort: {
    sdk: "X", label: "T:A", source: "i3c", title: "I3C SDR Read T-bit Controller Abort",
    description: "20 × 13 像素圆角徽章，内部绘制 T:A，使用主题中的警告/结束颜色。",
    note: "对应 I3C SDR 读数据或 IBI 负载第 9 位 T-bit：Target 在上升沿驱动高电平，但 Controller 在 SCL 高电平期间拉低 SDA 发起 Sr 中止读取。",
  },
};

export const MARKER_KINDS = Object.keys(MARKER_DESCRIPTIONS) as MarkerKind[];
export const SDK_MARKER_KINDS = MARKER_KINDS.filter((kind) => MARKER_DESCRIPTIONS[kind].source === "sdk");
export const I3C_MARKER_KINDS = MARKER_KINDS.filter((kind) => MARKER_DESCRIPTIONS[kind].source === "i3c");
export const DEMO_TOTAL_SAMPLES = 1_200;
export const DEMO_SAMPLE_RATE_HZ = 1_000_000;

export interface MarkerDemoLane {
  title: string;
  channel: number;
  initialHigh: boolean;
  edges: number[];
  markers: AnalyzerProtocolMarker[];
}

/** Display fixture, not a valid transaction from any particular protocol. */
export function createMarkerDemoLanes(): MarkerDemoLane[] {
  return [
    {
      title: "采样点 / 方块", channel: 1, initialHigh: false,
      edges: [90, 270, 510, 750, 990],
      markers: [
        { sample: 180, kind: "dot" }, { sample: 420, kind: "error_dot" },
        { sample: 660, kind: "square" }, { sample: 900, kind: "error_square" },
      ],
    },
    {
      title: "时钟边沿", channel: 6, initialHigh: false,
      edges: [60, 180, 300, 420, 540, 660, 780, 900, 1_020, 1_140],
      markers: [{ sample: 300, kind: "up_arrow" }, { sample: 420, kind: "down_arrow" }],
    },
    {
      title: "控制 / 叉号", channel: 5, initialHigh: true,
      edges: [120, 330, 690, 1_080],
      markers: [
        { sample: 120, kind: "start" }, { sample: 420, kind: "x" },
        { sample: 720, kind: "error_x" }, { sample: 1_080, kind: "stop" },
      ],
    },
    {
      title: "比特 / 状态", channel: 7, initialHigh: false,
      edges: [240, 480, 600, 720, 960, 1_080],
      markers: [{ sample: 360, kind: "one" }, { sample: 840, kind: "zero" }],
    },
    {
      title: "I3C SDR / IBI", channel: 2, initialHigh: true,
      edges: [100, 220, 340, 520, 640, 820, 960, 1_080],
      markers: [
        { sample: 150, kind: "i3c_restart" },
        { sample: 400, kind: "i3c_ibi_ack" },
        { sample: 680, kind: "i3c_ibi_nack" },
        { sample: 920, kind: "i3c_hot_join" },
        { sample: 1_080, kind: "i3c_parity_error" },
      ],
    },
    {
      title: "I3C HDR / Reset", channel: 3, initialHigh: true,
      edges: [140, 320, 500, 700, 880, 1_040],
      markers: [
        { sample: 180, kind: "i3c_hdr_enter" },
        { sample: 460, kind: "i3c_hdr_restart" },
        { sample: 760, kind: "i3c_hdr_exit" },
        { sample: 1_020, kind: "i3c_target_reset" },
      ],
    },
    {
      title: "I3C SDR T-bit", channel: 4, initialHigh: false,
      edges: [80, 260, 440, 620, 800, 980, 1_120],
      markers: [
        { sample: 160, kind: "i3c_tbit_0" },
        { sample: 380, kind: "i3c_tbit_1" },
        { sample: 600, kind: "i3c_tbit_continue" },
        { sample: 820, kind: "i3c_tbit_end" },
        { sample: 1_040, kind: "i3c_tbit_abort" },
      ],
    },
  ];
}
