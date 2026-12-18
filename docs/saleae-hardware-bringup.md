# Saleae Logic Pro 16 硬件接入记录

2026-12-17，现场设备为 `21a9:1006`，当前 USB 字符串为
`Cypress / WestBridge`，接口 0 没有 bulk 端点。系统可枚举，当前还没有
SigPilot 的 Saleae 采集驱动。USB 打开成功、固件提取成功和波形采集成功是不同的验收步骤。

## USB 权限已实测

`hml` 已属于 `plugdev`。安装的规则为
[`tools/saleae/70-sigpilot-saleae.rules`](../tools/saleae/70-sigpilot-saleae.rules)：

```udev
SUBSYSTEM=="usb", ENV{DEVTYPE}=="usb_device", ATTR{idVendor}=="21a9", MODE="0660", GROUP="plugdev", TAG+="uaccess"
```

本机安装到 `/etc/udev/rules.d/70-sigpilot-saleae.rules`，重新加载规则后，
仅向设备当前的 sysfs 路径 `/sys/bus/usb/devices/1-9` 发出 change 事件。
设备节点成为 `root:plugdev 0660`。以 `hml` 执行的 `O_RDWR`、
`libusb_open_device_with_vid_pid`、接口 0 的 claim/release 均成功。
不需要重新登录或重新插拔。本规则覆盖 VID `21a9` 下重新枚举的 PID；
没有修改其他厂商的权限。

复现安装：

```sh
sudo install -o root -g root -m 0644 tools/saleae/70-sigpilot-saleae.rules \
  /etc/udev/rules.d/70-sigpilot-saleae.rules
sudo udevadm control --reload-rules
# 然后重新插拔 Saleae，或仅对该设备的实际 sysfs 路径发出 change 事件。
```

## 官方安装包和资源提取

官网 <https://www.saleae.com/downloads/> 的 Linux x64 链接
`https://logic2api.saleae.com/download?os=linux&arch=x64` 当日重定向到：

<https://downloads2.saleae.com/logic2/Logic-2.4.51-linux-x64.AppImage>

- 安装包：213,060,088 字节。
- SHA-256：`7b70e349ed636146bd4877863e20ed9bc28c4d3c96b2e23d2ee55264ee379c4c`。
- SquashFS 起始偏移：944632。
- 硬件库路径：`usr/lib/logic/resources/linux-x64/libgraph_server_shared.so`。
- 硬件库：64,716,808 字节；SHA-256
  `8bcfaa6dd94fb718c0cd0fe2e72c136775d2cfaa8cbe64e69bc53c480e645407`。

下载、安装包目录读取和选择性解包在 `/dev/shm` 内存盘完成。
没有进行系统目录递归搜索，也没有启动完整 Electron 应用。
包内没有以独立文件存放的目标固件；资源嵌入上述 ELF 库。

[`extract_resources.py`](../tools/saleae/extract_resources.py) 读取明确指定的
ELF 文件，依据库中的 `{size, pointer}` 资源描述符和 ELF 相对重定位提取。
脚本锁定库 SHA-256；不把本版本的地址用于其他版本，不覆盖已有输出目录。

```sh
unsquashfs -no-progress -processors 1 -o 944632 -d /dev/shm/saleae-selected \
  /path/to/Logic-2.4.51-linux-x64.AppImage \
  usr/lib/logic/resources/linux-x64/libgraph_server_shared.so

python3 tools/saleae/extract_resources.py \
  /dev/shm/saleae-selected/usr/lib/logic/resources/linux-x64/libgraph_server_shared.so \
  --out .app-data/saleae/logic-2.4.51/firmware
```

本机已提取 11 个资源，共 3,873,633 字节，保存于以上 `.app-data` 目录。
`manifest.json` 包含原始地址、文件偏移、大小、SHA-256、硬件版本映射和验证结果。
这些本机资源位于仓库已有的忽略目录中。

| 资源 | 字节数 | 硬件版本 / ADC | 验证 |
| --- | ---: | --- | --- |
| `saleae-logicpro8-fx3.img` | 119824 | Logic Pro 8 FX3 | Cypress B0 镜像、完整分段、末尾记录与 checksum |
| `saleae-logicpro16-fx3.img` | 119824 | Logic Pro 16 FX3 | 同上；DeviceType 7 分支选择此资源 |
| `saleae-logicpro16-fpga-xilinx-rev0.bitstream` | 464196 | Rev 0 (`HMCAD1100`) | Xilinx Spartan-6 同步字 `0xAA995566` |
| `saleae-logicpro16-fpga-xilinx-rev1.bitstream` | 464196 | Rev 1 (`AD9637`) | 同上（现场设备实测为 `REV\x01`） |
| `saleae-logicpro16-fpga-xilinx-rev3.bitstream` | 464196 | Rev 3 (`ADS528x`) | 同上 |
| `saleae-logicpro16-fpga-00.bitstream` | 358142 | Rev 4 (`ADS528x`) | Lattice ECP5 header、配置前导、Pro16 design name |
| `saleae-logicpro16-fpga-01.bitstream` | 449621 | Rev 5/6 (`ADS528x`) | 同上 |
| `saleae-logicpro16-fpga-02.bitstream` | 419030 | Rev 10 (`ADS528x`) | 同上 |
| `saleae-logicpro16-fpga-03.bitstream` | 338159 | Rev 13 (`ADS528x`) | 同上 |
| `saleae-logicpro16-fpga-04.bitstream` | 339053 | Rev 14 (`ADS528x`) | 同上 |
| `saleae-logicpro16-fpga-05.bitstream` | 337392 | Rev 15 (`ADS528x`) | 同上 |

Pro16 固件 SHA-256 为
`6b3c9b719a85c8e8493ad7129e4957b3561afb359d2bea6912a65ddcfa51190a`，
四段目标地址分别为 `0x100`、`0x40003000`、`0x40013000`、`0x40030000`，
入口 `0x4000e020`，checksum 为 `0x7da6af05`。

## 直接 USB 驱动实现（无 Saleae 上位机/sidecar 依赖）

驱动已按 `PxlogicDriver` / `KingstLa2016Driver` 同等架构直接实现于
[`crates/sigpilot-core/src/saleae_logic_pro.rs`](../crates/sigpilot-core/src/saleae_logic_pro.rs)
（设备 scheme：`usb-saleae`），不加载或调用 `libgraph_server_shared.so`：

- **FX3 引导**：检测到接口 0 无 bulk 端点时，通过 EP0 vendor `0xA0` 分段上传
  `saleae-logicpro16-fx3.img` 并跳转到入口 `0x4000e020`，等待重新枚举出
  EP `0x01` / `0x81` / `0x82`。
- **加密控制通道（EP `0x01` / `0x81`）**：实现 LFSR `SimpleEncryption`
  （`RESEED_KEY = 0x354B248E`，5B reseed 头字节明文置位 `0x20`）、`Ping`
  (`0x7D 0x55 -> 0xAA`)、`ReadEeprom` (`0x07`)、`ResetFpga` (`0x7E`)、
  `WriteConfigurationData` (`0x7F`, `flag_bit3 = true`)、`WriteRegisters`
  (`0x80`，已从 FX3 ARM926 固件反汇编确认每次写后必回 1B `0x00` ACK)、
  `ReadRegisters` (`0x81`)、`StartRead` (`0x01`)、`StopStream` (`0x02`)。
- **FPGA 配置与采集**：按 EEPROM `0x20..0x26` 的 `REV<major>` 自动选择对应
  Xilinx Spartan-6 或 Lattice ECP5 比特流，检查寄存器 `0x7F` 响应并按需烧录；
  通过 `BulkInPool` 异步读取 EP `0x82` 32-bit GPIF MSB-first 采样字并实时解包为
  SigPilot 通用 `u16` 交错格式，同时支持 `Buffer` 和 `Stream` 模式以及软件协议触发。
- **接入范围**：已接入 `DeviceRegistry::with_builtin_drivers()`、`src-tauri/src/main.rs`、
  `protocol_trigger.rs`、`sigpilot-mcp`、`sigpilot-analysis` 和 `src/lib/protocolTrigger.ts`，
  并提供实机冒烟测试工具 `cargo run -p sigpilot-core --bin saleae_smoke`。

## 当前状态与实机验收结果

- 已通过 `sigpilot-core` 全量测试（155 项单测 + 4 项集成测试，含 `saleae_logic_pro` 10 项协议/DMA/解包测试）。
- 已实机打通并验收 Saleae Logic Pro 16（`usb-saleae:21a9:1006:1:87`，`REV 1.0`，`id c38882e1aee4df93`，Xilinx Spartan-6 + AD9637，USB 2.0 High Speed）完整直连 USB 数据通路：
  1. **冷启动 FX3 引导与重枚举**：EP0 `0xA0` 上传 `saleae-logicpro16-fx3.img` 并跳转 `0x4000e020`，重新枚举出 EP `0x01`/`0x81`/`0x82`。
  2. **加密控制通道与 FX3 DMA 约束修复**：
     - 禁止对 `EP 0x01` 调用 `clear_halt`（FX3 固件 `CLEAR_FEATURE(ENDPOINT_HALT)` 误用无限模式 `SetXfer(0)`，会导致下一条命令落入 `AssertLoop`）；仅清理 `EP 0x81`。
     - 修正 `CMD_WRITE_CONFIG_DATA` 分块上限为 USB2 `508B` / USB3 `1020B`（含 4B 协议头恰好满足 FX3 `CommandRxChannel` 的 512B/1024B DMA 缓冲区）。
  3. **Xilinx Spartan-6 + AD9637 实机初始化与 EP `0x82` 采集**：
     - 补齐 `AD9637` 初始化/上下电、Xilinx `reg 0x00` 分步释放复位（`0x1E -> 0x1C -> 0x18 -> 0x08 -> 0x00`），以及 Xilinx 必需的 EEPROM `0x10..0x20` 16 字节硬件密钥流式写入 FPGA `reg 0x17`（脉冲 `reg 0x00 = 0x40` 后写入）。
  4. **`saleae_smoke` 实机通过**（含冷重烧 `SIGPILOT_SALEAE_FORCE_FPGA=1` 与连续复用）：
     - `prepare`：2.63s 烧录 `saleae-logicpro16-fpga-xilinx-rev1.bitstream`（464,196B），复用仅需 ~25ms。
     - `Buffer` 模式（10 MHz / 100 ms / 16 通道）：实测采集 `1,000,000` 样本（2,000,000 字节），耗时 `0.20s`。
     - `Stream` 模式（25 MHz / D0..D3 / 200 ms 取消）：实测采集 `~3,047,424` 样本（6,094,848 字节），耗时 `0.21s`，取消与停流干净无挂死。
- 待后续外接已知信号源（如 UART/SPI/I2C 或方波）验收各通道边沿与协议解码波形。

## Electron 到硬件的真实调用链

官方 `package.json` 的入口是 `dist/main.js`，前端代码在
`dist/logic/bundle.js`，使用 `@saleae/graph-interface`：

```text
Electron 主进程设置 logic_shared_path / python_home_path
  → 前端 loadDirect(...)
  → @saleae/graph-interface 的 Instance
  → graph-interface.node（Node-API）
  → libgraph_server_shared.so
  → 设备扫描、固件加载、FPGA 配置、USB 传输
```

`Instance` 的参数是 `graphServerSharedPath`、`pythonHomePath`、`logPath`、
`scanForDevices`、`msoDcCalibrationStorageRoot`。
`send()` 将请求序列化为 JSON 传给 `_send()`；`recv()` 从 `_tryRecv()`
取得响应并解析。USB 协议没有用 JavaScript 实现。

前端已核实的协议入口：

| 阶段 | 原生图节点或请求 |
| --- | --- |
| 扫描设备列表 | `Saleae::Graph::DeviceListNode` |
| 创建采集节点 | `Saleae::Graph::LogicDeviceNode` |
| 获取默认配置 | `Saleae::Graph::GetDefaultLogicDeviceConfigurationRequest` |
| 占用设备 | `Saleae::Graph::AcquireLogicDeviceRequest`，参数 `deviceInstanceId` |
| 设置采样率 | `Saleae::Graph::LogicDevice::SetSampleRate`，参数 `analog` / `digital` |
| 启动采集 | `Saleae::Graph::LogicDevice::StartCapture` |
| 停止采集 | `Saleae::Graph::LogicDevice::StopCapture` |
| 释放设备 | `Saleae::Graph::ReleaseDeviceRequest` |

请求经 `GraphActions::RouteAction` 路由至采集节点。硬件库中存在
`GetFirmwareForDeviceType`、`DownloadFirmware`、`LogicProfessionalDevice`
及 libusb 实现；`GetFirmwareForDeviceType` 的 DeviceType 6/7 分别选择
上表的 Pro 8/Pro 16 镜像。这证明上位机包含并选择相关固件，尚不足以
判断设备内部是否另外保存了备用镜像或启动代码。

现有 `native/saleae-graph-sidecar` 已使用 C ABI 加载原生 GraphServer，
但只支持 macOS arm64、旧版本 ABI，且关闭设备扫描。
**不能直接把这个旧 sidecar 用于本次 Linux 2.4.51 硬件。**
2.4.51 的 `CreateGraphServer` 实现实际读取 5 个参数，旧代码只声明 3 个。
后续适配必须以新包的 Node 绑定为准。

## 后续验收

1. 核实当前版本的初始化 ABI、固件加载/重新枚举与 FPGA 选择流程。
   可以通过隔离的原生宿主复用官方库，也可以据验证后的 USB 协议实现驱动。
2. 验证真实设备列表、能力查询、占用与释放。
3. 完成样本输出到 SigPilot 通用采集数据格式的适配，再接入
   `DeviceRegistry` 和桌面采集路径；远程工作台复用该主机路径。
4. 使用已知信号源验证通道、采样率、停止/取消、波形和远程采集。

当前完成的是权限打通、官方资源提取和调用链核实；尚未验收 Saleae 实际采样。
