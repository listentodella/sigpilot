# 协议标识 Demo

无需硬件或 Tauri，展示 SigPilot 当前支持的全部 **26 种协议标识**（12 种 Saleae SDK 通用标识 + 14 种 I3C 语义扩展标识，含 5 种 SDR T-bit 徽章）。
使用应用实际的 `src/lib/analyzerMarkerDrawing.ts`，不是另一套 SVG 仿制图。

## 启动

在项目根目录执行：

```sh
pnpm demo:markers
```

浏览器访问 **http://127.0.0.1:1421/**。默认端口被占用时，可以使用
`pnpm demo:markers --port 1422`。不要直接双击 `index.html`，页面需要 Vite 编译 TypeScript。

## 展示内容

- 7 条合成数字波形，覆盖全部 26 种标识（含 14 种 I3C 语义徽章）。
- 每个标识的 **1× 实际大小**和 **4× 放大**图鉴；点击卡片或波形上的标识查看说明。
- 波形时间缩放、平移、视图复位；标识默认保持实际大小，也可选择演示放大。
- 深色 / 浅色主题、图鉴普通标识的通道颜色调整。
- 选中标识对应的 SigPilot 数据与 Saleae SDK 调用示例。
- “导出 PNG”保存当前视口的波形图（不是采集文件）。

**这是可视化 fixture，不是有效的 I3C / SPI / SWD 事务，也不执行协议解码。**
类型文字、选中光圈、2× / 4× 放大是 Demo 辅助显示，不是应用的新能力。
图鉴颜色只影响图鉴和详情预览；波形颜色来自对应通道的主题颜色。

| SigPilot `kind` | Saleae SDK | 外观 |
| --- | --- | --- |
| `dot` | `Dot` | 采样圆点 |
| `error_dot` | `ErrorDot` | 错误圆点 |
| `square` | `Square` | 小方块 |
| `error_square` | `ErrorSquare` | 错误方块 |
| `up_arrow` | `UpArrow` | 上升沿箭头 |
| `down_arrow` | `DownArrow` | 下降沿箭头 |
| `x` | `X` | 普通叉号 |
| `error_x` | `ErrorX` | 错误叉号 |
| `start` | `Start` | 开始圆点 |
| `stop` | `Stop` | 结束方块 |
| `one` | `One` | 方框内数字 1 |
| `zero` | `Zero` | 方框内数字 0 |
| `i3c_restart` | `Square` (I3C `restart`) | 圆角徽章 `Sr`（开始色） |
| `i3c_ibi_ack` | `One` (I3C `ibi` ACK) | 圆角徽章 `IBI`（开始色） |
| `i3c_ibi_nack` | `Zero` (I3C `ibi` NACK) | 圆角徽章 `IBI×`（警告/结束色） |
| `i3c_hot_join` | `X` (I3C `hot_join`) | 圆角徽章 `HJ`（通道色） |
| `i3c_hdr_enter` | `X` (I3C `ccc` ENTHDR0) | 圆角徽章 `HDR`（通道色） |
| `i3c_hdr_restart` | `Start` (I3C `hdr_restart`) | 圆角徽章 `HR`（开始色） |
| `i3c_hdr_exit` | `Stop` (I3C `hdr_exit`) | 圆角徽章 `HX`（结束色） |
| `i3c_target_reset` | `ErrorX` (I3C `target_reset`) | 圆角徽章 `RST`（错误色） |
| `i3c_parity_error` | `ErrorDot` (I3C `data`/`ccc`) | 圆角徽章 `PAR`（错误色） |
| `i3c_tbit_0` | `Zero` (I3C SDR Write/`ccc`) | 圆角徽章 `T0`（通道色，低优先级） |
| `i3c_tbit_1` | `One` (I3C SDR Write/`ccc`) | 圆角徽章 `T1`（通道色，低优先级） |
| `i3c_tbit_continue` | `Dot` (I3C SDR Read/`ibi_payload`) | 圆角徽章 `T:C`（开始色，低优先级） |
| `i3c_tbit_end` | `Square` (I3C SDR Read/`ibi_payload`) | 圆角徽章 `T:E`（警告/结束色，低优先级） |
| `i3c_tbit_abort` | `X` (I3C SDR Read/`ibi_payload`) | 圆角徽章 `T:A`（警告/结束色，低优先级） |

颜色、字体和尺寸来自当前 SigPilot 绘制实现，不宣称与 Saleae SVG 像素完全一致。

## 使用示例

### Saleae 兼容的 C++ 解码器

下面的片段依次输出 12 种标识。同一通道按采样编号递增添加，采样位置必须落在实际捕获范围内。

```cpp
using Type = AnalyzerResults::MarkerType;
const Type types[] = {
    AnalyzerResults::Dot, AnalyzerResults::ErrorDot,
    AnalyzerResults::Square, AnalyzerResults::ErrorSquare,
    AnalyzerResults::UpArrow, AnalyzerResults::DownArrow,
    AnalyzerResults::X, AnalyzerResults::ErrorX,
    AnalyzerResults::Start, AnalyzerResults::Stop,
    AnalyzerResults::One, AnalyzerResults::Zero,
};

// results 是 AnalyzerResults 派生实例，channel 是目标 Channel。
for (U64 i = 0; i < 12; ++i)
    results.AddMarker(100 + i * 100, types[i], channel);
results.CommitResults();
```

真实解码器应在识别到对应事件时添加，而不是无条件在时钟上铺满这些类型。

### SigPilot 渲染数据

标识位于通道的 `AnalyzerTrackWindow.protocol_markers`。
通道编号属于 track，单个标识只有采样位置和类型：

```ts
import type { AnalyzerProtocolMarker } from "../../src/lib/api";

const kinds: AnalyzerProtocolMarker["kind"][] = [
  "dot", "error_dot", "square", "error_square",
  "up_arrow", "down_arrow", "x", "error_x",
  "start", "stop", "one", "zero",
];
const protocol_markers: AnalyzerProtocolMarker[] = kinds.map((kind, index) => ({
  sample: 100 + index * 100,
  kind,
}));
// 放入对应通道的 track；这段代码不是新的应用数据注入 API。
```

普通 `X` 不等于错误：SWD 可用它表示 turnaround。I3C C++ 解码器仍保留 Saleae SDK 12 种基础枚举输出以维持兼容性；SigPilot 解码管线会结合 FrameV2 语义自动将其升级为 14 种专属 I3C 语义徽章，在波形上直接区分 `Sr`、`IBI`、`IBI×`、`HJ`、`HDR`、`HR`、`HX`、`RST`、`PAR` 以及低优先级第 9 位 T-bit 徽章 `T0`、`T1`、`T:C`、`T:E`、`T:A`。

## 检查和构建

```sh
node --test tests/analyzer-marker-demo.test.ts tests/analyzer-marker-drawing.test.ts tests/analyzer-markers.test.ts
pnpm exec tsc --noEmit
pnpm exec tsc --project tools/analyzer-markers-demo/tsconfig.json --noEmit
pnpm exec vite build --config tools/analyzer-markers-demo/vite.config.ts
```

构建结果在此目录的 `dist/`。可使用
`pnpm exec vite preview --config tools/analyzer-markers-demo/vite.config.ts --port 1421`
预览构建后的页面。
