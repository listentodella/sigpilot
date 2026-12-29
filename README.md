<p align="center">
  <img src="src-tauri/icons/icon.png" width="88" alt="SigPilot logo" />
</p>

<h1 align="center">SigPilot</h1>

<p align="center">
  为逻辑分析仪爱好者打造的跨平台信号分析工作台<br />
  <em>An independent desktop workbench for logic analyzers.</em>
</p>

<p align="center">
  <a href="https://github.com/listentodella/sigpilot/releases">下载</a> ·
  <a href="#快速体验">快速体验</a> ·
  <a href="#远程调试与协同工作台">远程调试</a> ·
  <a href="#无头-cli-与-agent-skill">无头 CLI 与 Skill</a> ·
  <a href="#硬件与平台">硬件与平台</a> ·
  <a href="#参与共建">参与共建</a>
</p>

![SigPilot 启动页：本机设备、连接远端主机与加载采集文件入口](docs/images/start-screen.png)

*桌面端启动页：左侧连接本机 USB 逻辑分析仪或试用演示设备，右侧直接接入局域网 / VPN 远端 SigPilot 主机，下方支持拖放加载已有采集文件。*

## 为什么做 SigPilot？

一台逻辑分析仪的价值，不只在于能采到信号，也在于能否快速找到问题：放大某个脉冲、读出一段串口通信、定位协议帧、比较时间间隔，再把采集与分析结果分享给别人。

SigPilot 希望把这些操作放在同一个桌面工作台里，并逐步让不同厂商的硬件共享这套体验。当前使用 **Tauri + React + Rust**：Rust 负责设备、采集和波形索引，前端负责交互，原生协议解码器在独立进程中运行。

项目仍在积极开发。欢迎嵌入式开发者、硬件爱好者和桌面应用开发者一起测试、修复和扩展。**没有硬件也可以通过演示设备体验界面，参与 UI、文档与测试。**

## 现在可以做什么？

![SigPilot 暗色工作台：数字波形、串口解码气泡与结果表](docs/images/workbench-dark.png)

*实际运行的 SigPilot 前端：演示设备生成串口数据，波形上的字节气泡与右侧结果表同步显示。截图来自浏览器演示模式，不是硬件采集，也不是设计稿。*

| 场景 | 当前能力 |
| --- | --- |
| 看波形 | 多通道数字波形、平移与缩放、通道排序和尺寸调整、边沿导航 |
| 读协议 | 解码气泡、结果表、搜索与跳转；串口、I²C、SPI、CAN 等协议后端 |
| 协议内容触发 | 桌面 Stream 采集实时匹配 UART 字节序列、I²C 地址/数据/NACK、SPI 数值序列；按样点保留触发前后波形，提供等待与内存上限；[配置与使用](docs/protocol-trigger.md) |
| 做测量 | 交互式测量、区间测量、时间标记与注释 |
| 保存与分享 | 统一无损稀疏 `.sigcap`、`.pxl` 工作区、`.pxcap` 采集文件，纯 Rust `.sal`（Saleae Logic 2）读写互转，`.sr` / VCD 导出、截图与诊断日志 |
| 调整工作台 | 中文 / English、5 个内置主题、自定义主题与通道配色 |
| 无硬件试用 | 演示数字与模拟信号，按已配置解码器生成可分析的数据 |
| 无头 CLI 与 Agent Skill | 独立 `sigpilot` 命令行工具，无需启动桌面 GUI 即可完成多品牌硬件采集（`.sigcap`）、SPI/I²C/UART 原生 LLA + Python HLA 解码、时序/边沿测量与格式互转；内置 `sigpilot skill install` 一键为 Claude Code / Codex / Cursor 安装版本匹配的 Agent 技能；[查看用法](#无头-cli-与-agent-skill) |
| AI 助手接入（桌面 MCP） | 独立 AI / MCP 侧栏、Codex/Claude Code 注册命令、Cursor 安装入口、统一的本机 HTTP 地址与 OAuth 授权、连接自检和 stdio 兼容桥；[MCP 设备采集](docs/mcp-capture.md)：枚举、能力查询、启动/停止、独立采集标签与控制权限；MCP 分析：精确测量、协议检索/关联、电平与序列回放、离线触发能力编译、四类标记/撤销、共享解码配置、多通道时序、完整结果保存、派生采集及报告导出；[接入说明及当前限制](docs/mcp.md) |
| 运行命令行工具 | 桌面内嵌真实终端，悬浮置顶、拖动与调整大小，收起为按钮后保留 shell 会话；启动用户默认 shell，用户自行运行已有 CLI；[终端使用说明](docs/floating-terminal.md) |
| 浏览器直连（开发预览，暂未公开部署） | PXLogic 本机 USB 授权与缓冲采集、波形游标和边沿跳转、保存 .pxcap；[启动与系统驱动](docs/webusb.md) |
| 远程调试与多人协同 | 局域网 / Tailscale / VPN 远程工作台：支持**桌面端原生连接**（单窗口本地+远端混合标签、VS Code 风格独立远端窗口）与**浏览器免安装直连**；支持无头 `sigpilot serve` 常驻服务、最多 8 端并发、独立视口、按会话控制权流转、草稿隔离与经授权的远程硬件抓包及原生格式导出；[查看介绍](#远程调试与协同工作台)，[详细说明](docs/remote-workbench.md) |

模拟波形的演示支持不等于所有硬件都支持模拟采集；真实能力由设备驱动提供。

### 主题画廊

![SigPilot 五种主题的错位层叠总览：半透明背景卡片与清晰的前景工作台](docs/images/theme-overview.png)

*由同一段演示采集的五张真实界面截图排版合成；透明度、圆角与阴影仅用于主题展示，不代表应用窗口本身的外观。*

内置 **Saleae Dark、Midnight Aurora、Solarized Night、Terminal Green、Lab Light**。查看 [主题介绍与五种完整界面预览](docs/ui-themes.md#主题预览)，了解各主题配色、自定义主题和逐通道颜色设置。


## 快速体验

### 使用发布包

1. 在 [Releases](https://github.com/listentodella/sigpilot/releases) 下载适合系统的产物，以该版本实际列出的文件为准。
2. Windows 解压便携 ZIP 后启动 `sigpilot-desktop.exe`（同目录还包含无头命令行 `sigpilot-cli.exe` 与 MCP 桥接 `sigpilot-mcp-bridge.exe`）。**保留旁边的 `resources` 目录**，不要只移动 exe。
3. 没有设备时，点击 **「试用演示 Logic 设备」**。
4. 添加一个 **Async Serial** 解码器，保留默认参数并保存，然后开始采集、停止。
5. 放大波形，查看解码气泡；在解码器侧栏打开数据表，尝试搜索和定位帧。

当前已发布的 `v1.0.3` 提供 Windows x64 便携包。工作流也面向 Linux x64、macOS Apple Silicon / Intel，但各平台构建和发布可能独立失败，**不能仅凭存在 CI 配置就认为该版本已有可用安装包**。查看 [Actions](https://github.com/listentodella/sigpilot/actions/workflows/build-cross-platform.yml) 可了解对应构建状态。

### 在浏览器中体验前端

需要 Node.js 22.13+ 和 pnpm 11.7.0：

```bash
git clone https://github.com/listentodella/sigpilot.git
cd sigpilot
pnpm install --frozen-lockfile
pnpm dev
```

打开终端显示的地址，默认是 `http://127.0.0.1:1420`。浏览器模式使用演示后端，可体验波形、解码结果与主题；**不提供原生 USB 采集或真实 sidecar 执行**。要在浏览器连接本机 PXLogic，请运行 `pnpm dev:webusb`，打开 `http://127.0.0.1:1421/`。详见 [WebUSB 本地工作台](docs/webusb.md)。

## 远程调试与协同工作台

当逻辑分析仪固定连接在实验室工位、Linux 测试机或异地开发机上时，无需搬动设备或远程桌面串流——SigPilot 通过局域网或 Tailscale / VPN 直接把稀疏波形帧、协议解码与硬件采集能力共享给远端，**本地流畅缩放平移，远端无需安装任何 USB 驱动**。

### 1. 在连接硬件的主机端开启服务

| 启动方式 | 适用场景 | 操作方式 |
| --- | --- | --- |
| **桌面端一键共享** | 现场已有桌面窗口 | 打开右侧栏 **远程工作台 → 共享本机**（快捷键 `N W`），勾选「允许局域网 / VPN 连接」（自动识别本机 LAN 与 Tailscale 多地址），按需选择「访问码保护」或「公开分享」并勾选编辑/采集权限，点击开启 |
| **无头命令行 / 常驻服务** | 无显示器 Linux / macOS 实验室主机 | 使用 `sigpilot serve` 启动，或通过 `sigpilot serve install` 注册为 `systemd --user` / `launchd` 后台常驻服务（升级二进制后再次运行会自动平滑替换旧实例） |

```bash
# 信任局域网 / Tailscale 下免登录完整控制（默认端口 10532，自动放行本机 LAN + VPN 地址）
sigpilot serve --lan --public --full

# 访问码保护模式（启动时打印随机访问码）
sigpilot serve --lan --full

# 注册为开机自启的用户级常驻后台服务（Linux systemd / macOS launchd）
sigpilot serve install --lan --public --full
sigpilot serve status
```

### 2. 在开发机端连接（桌面端原生 + 浏览器双形态）

- **桌面端单窗口混合标签（推荐）**：打开本机 SigPilot 桌面端，在启动页右侧 **「连接远端主机」** 或底部 `+` 新建会话菜单输入主机地址并点击 **「添加到当前窗口」**。远端主机的 USB 设备会与本机设备并排呈现，远端标签带地球标识，同一窗口即可同时调试本机与多台远端设备；支持同标签原地重抓、原生文件对话保存/导出（`.sigcap` / `.sal` / `.sr` / `.vcd` / `.pxl`）以及最近主机快捷记忆。
- **桌面端独立远端窗口（VS Code 风格）**：从启动页或右侧栏 **「远程工作台 → 连接远端」** 点击 **「独立窗口打开」**，为单台远端主机开启专注的 `SigPilot Remote` 独立窗口，不打扰主窗口的本地调试。
- **浏览器免安装直连**：把地址直接发给同事，浏览器打开即可使用同一套工作台界面，支持查看波形、测量、解码、标注与经授权的远程抓包。

### 3. 多人协同与安全边界（最多 8 端并发）

- **独立视口互不干扰**：每个已连接的桌面端或浏览器在每个采集会话中都保持独立的缩放和平移视口。
- **按会话控制权与草稿隔离**：同一采集会话同一时刻只由一名控制者同步写回共享状态（标记、通道名称/排序、笔记、分析仪配置、裁剪与原地重抓）；非控制者的修改与标注仅在本地草稿态生效，不会污染共享现场，支持在线申请/同意/移交/释放控制权及宿主机仲裁。
- **硬件采集锁与会话解耦**：硬件锁按 `device_id` 独立管理；只要具备采集权限且目标硬件空闲，任意成员都可新建独立会话发起采集，不阻塞他人分析已有波形。
- **严格校验与传输边界**：所有非 GET 请求均校验 `Host` / `Origin` 一一匹配与 `HttpOnly; SameSite=Strict` 会话 Cookie；桌面端内置 Rust HTTP 代理隔离各主机 Cookie，不开放跨站 CORS。

更多权限模型、请求预算、反向代理 HTTPS 配置与真机验证记录见 [远程工作台完整文档](docs/remote-workbench.md)。

## 无头 CLI 与 Agent Skill

除了桌面端与 MCP 协同模式外，SigPilot 还提供独立的无头命令行工具 **`sigpilot`**（`crates/sigpilot-cli`），适用于 **AI Agent 托管抓包分析、无桌面环境（SSH/Linux 服务器）调试以及自动化测试脚本**——无需打开桌面 GUI，也无需停留在 SigPilot 源码仓库内。

### 核心能力与常用命令

所有命令均支持 `--json` 结构化输出，采集默认保存为全品牌统一的无损稀疏格式 **`.sigcap`**，并可直接读写或互转 `.sal`（纯 Rust 实现，无官方重型运行时依赖）、`.vcd`、`.sr`、`.pxl`、`.pxcap`：

```bash
# 1. 枚举已连接的逻辑分析仪与硬件能力（Saleae / Kingst / PXLogic / Demo）
sigpilot devices --caps --json

# 2. 无头抓包到 .sigcap，并返回各通道跳变次数、占空比与信号健康告警
sigpilot capture \
  --rate 50M --duration 500ms --channels 0-3 --threshold 3.3 \
  --label 0=SCLK,1=MOSI,2=MISO,3=CS \
  --out /tmp/capture.sigcap --json

# 3. 协议解码（Saleae Native LLA + 可选 Python HLA），摘要上屏、全量落盘 JSONL
sigpilot decode /tmp/capture.sigcap \
  --protocol spi --sclk 0 --mosi 1 --miso 2 --cs 3 --mode 0 \
  --hla qmi8660 --out-frames /tmp/frames.jsonl --limit 20 --json

# 4. 精确时序、脉宽/频率与边沿时间戳查询
sigpilot info /tmp/capture.sigcap --json
sigpilot measure /tmp/capture.sigcap --channel 0 --json
sigpilot edges /tmp/capture.sigcap --channel 3 --direction falling --limit 30 --json

# 5. 纯 Rust 格式互转与本地 Python HLA 管理
sigpilot convert /tmp/capture.sigcap /tmp/capture.sal   # 导出给 Saleae Logic 2
sigpilot convert /tmp/capture.sigcap /tmp/capture.vcd   # 导出给 GTKWave
sigpilot convert /tmp/capture.sigcap /tmp/capture.sr    # 导出给 PulseView / sigrok
sigpilot hla list --json
sigpilot hla install /path/to/extension-dir --name my-hla
```

> 没有物理硬件时，传入 `--device demo` 即可走通完整的采集、解码与转换链路。

### 内置 AI Agent Skill（零配置自安装）

`sigpilot` 二进制内置了与当前版本严格匹配的 `SKILL.md`（定义设备探测、信号健康检查、协议解码与格式导出 SOP）。安装好 CLI 后，可在任意目录执行：

```bash
# 查看 Claude Code / Codex / Cursor / ~/.agents/skills 的当前安装状态
sigpilot skill status

# 自动安装到本机已检测到的 Agent 技能目录（默认保留已有软链接托管，不覆盖）
sigpilot skill install

# 或指定目标（auto / all / claude / codex / cursor / agents / 自定义路径）
sigpilot skill install --target claude,codex
sigpilot skill print   # 直接输出内置 SKILL.md 内容
```

### 安装方式

桌面端和 CLI 默认包含 [IMU Register Decoders](resources/hlas/imu-registers/README.md)，支持 BMI323、ICM-42688-P、ICM-45608、LSM6DSV、QMI8660、QMI8658、QMA6100P 和 QMA6101T 的 I²C、SPI 解码。前六款还支持 I3C SDR，其中 QMI8658BJ 不支持 IBI。桌面端先添加 Saleae Native 总线解码器，再在「解码器 → ＋ → Extension」选择芯片和上游输入。CLI 可直接使用 `--hla QMI8658`。用户安装的同名同入口 HLA 优先，升级时请检查 `sigpilot hla list --json` 中的路径。

运行时资源（固件、FPGA bitstream、Saleae 原生 LLA sidecar、Python HLA 宿主）会自动从可执行文件真实路径旁的 `resources/` 或 `~/.local/share/sigpilot/` 解析（支持软链接调用，零重复拷贝；可用 `SIGPILOT_HOME` 覆盖）。

- **从源码一键构建安装（当前仓库推荐）**：
  ```bash
  ./tools/install-cli.sh
  sigpilot skill install
  ```
  会将 release 版 `sigpilot` 安装到 `~/.local/bin/sigpilot`，并将运行时资源同步到 `~/.local/share/sigpilot/`。
- **独立预编译包安装（无需克隆仓库）**：
  后续包含 `sigpilot-cli-*` 产物的 Release 发布后，可使用 [tools/install-sigpilot-cli.sh](tools/install-sigpilot-cli.sh) 一键安装预编译包并创建软链接：
  ```bash
  curl -fsSL https://raw.githubusercontent.com/listentodella/sigpilot/main/tools/install-sigpilot-cli.sh | sh -s -- --with-skill
  ```
  桌面端打包（Windows 便携包、Linux `.AppImage`/`.deb`、macOS `.app`）也会一并内嵌 `sigpilot` sidecar，与桌面端共用同一份 `resources/`。

## 硬件与平台

项目面向多种设备，但「能发现 USB 设备」「能准备设备」「能稳定采集」是不同的验证阶段。

| 设备 | 当前状态与要求 |
| --- | --- |
| 演示设备 | 无需硬件；适合先体验界面、无头 CLI 与协议解码 |
| Saleae Logic Pro 16 | 已实现 USB 直连固件加载、FPGA 配置与数字采集（已在 Linux 实机验证）；随包提供非 MSO 固件/bitstream（见 [固件来源说明](resources/firmware/saleae/PROVENANCE.md) 与 [硬件 bring-up 记录](docs/saleae-hardware-bringup.md)） |
| PXLogic | 已接入准备与采集流程，Windows 已有实际使用验证；其他系统、板型和采集设置欢迎补充验证 |
| Kingst LA2016 / LA 系列 | 已有识别、固件准备与采集实现；需要用户提供匹配的 Kingst 固件，具体型号、板卡修订和系统组合仍需实测 |
| 其他逻辑分析仪 | 欢迎增加独立驱动和验证记录；不是所有 USB 逻辑分析仪都能即插即用 |

**连接前先退出厂商上位机和其他采集程序。** 例如 KingstVIS 占用 LA2016 时，SigPilot 可能发现设备但无法打开它。

桌面端和 CLI 的低速 Stream 采集会按实际传输量缩小 USB 读取块。以下处理不适用于 Buffer 模式：

- Kingst LA2016 在单通道、采样率不高于 1 MHz 时，硬件同时传输相邻的一路，避免起始数据错位。额外通道的数据不会进入波形、文件或诊断预览。
- PXLogic 在无硬件触发、外触发和触发输出的标准解码模式下，若填满 4 KiB 需要超过 100 ms，会选择支持的整数倍采样率，再从第一个样点起等间隔抽取。显示、保存和进度均使用所选采样率；实际硬件速率与抽取倍数可在诊断中查看。

- Windows：设备必须使用 libusb 可访问的驱动。只有排除程序占用后仍无法访问，才检查驱动绑定；更换厂商驱动可能影响原厂软件。
- Linux：检查 USB 权限与设备访问规则，以及是否有其他进程占用。
- PXLogic 所需 bitstream 随项目提供于 `resources/bitstreams`，许可证见 [原始说明](resources/bitstreams/LICENSE.txt)。
- Kingst 固件不随项目分发。将合法取得的匹配文件放在单独目录，并设置 `SIGPILOT_KINGST_FIRMWARE_DIR`。

```powershell
# Windows PowerShell：随后从同一终端启动桌面应用
$env:SIGPILOT_KINGST_FIRMWARE_DIR = "C:/path/to/kingst-firmware"
```

```bash
# macOS / Linux
export SIGPILOT_KINGST_FIRMWARE_DIR=/path/to/kingst-firmware
```

**LA2016 桌面端 Stream 时长**：每个采样时刻按 16 位（2 字节）存储，少开通道能减少 USB 流量，但同一采样率下不会按比例延长采集。20 MHz 时，1 GiB 约可记录 26.8 秒，4 GiB 约 107 秒；边沿索引和解码结果也占用预算。若波形停在旧位置，先看底部样本数是否仍增长。若 USB 数据流中断，桌面端会停止采集并保留已收到的样本，扩大采集内存不能补回中断的数据。

## 协议解码：复用生态，也明确边界

SigPilot 使用独立 sidecar 承载协议解码，避免把硬件采集、界面和解码器绑成一个整体。

- **Saleae Native**：基于 vendored Analyzer SDK、兼容运行时和 26 个 standalone 解码器构建。当前 standalone 后端不要求用户安装官方 Logic 2；支持范围不等同于官方应用全部功能。
- **Sigrok Native**：使用 PXView 的 `libsigrokdecode` 分支，提供 215 个 C 解码器和 221 个 Python 解码器的目录。直接数字输入解码器可通过通用稀疏 runner 执行；依赖协议栈或模拟输入的部分条目仍为 `catalog_only`。**目录数量不代表每个协议都已实测可用。**
- UART、I²C、SPI、I²S、CAN、LIN、Simple Parallel 等已有 fixture 验证。CAN-FD 尚需更完整的 FD/BRS fixture，不能据此声称完整协议符合性。

后端细节与验证方式见 [Saleae sidecar](native/saleae-analyzer-sidecar/README.md) 和 [Sigrok sidecar](native/sigrok-analyzer-sidecar/README.md)。
HLA 的首版兼容边界、运行时布局、信任边界与验证记录见 [Saleae HLA 兼容说明](docs/hla-compatibility.md)。HLA 使用项目原创的兼容层和独立 CPython 宿主，不复制 Logic 2 的私有运行时；这不是对全部 Saleae HLA API 的兼容承诺。

## 参与共建

不必先熟悉整个项目。以下工作都能帮助项目变得更好：

- **硬件验证**：提交设备型号、板卡修订、系统、采样率、通道数与采集模式，附上诊断日志和可复现步骤。
- **协议测试**：贡献短小、可公开的采集或 fixture，并说明预期字节、帧和边沿时间；特别欢迎边界条件及 CAN-FD 案例。
- **跨平台体验**：测试 Windows、Linux 桌面和 macOS Intel 的启动、USB 访问、剪贴板与打包行为。
- **交互与文档**：改进键盘操作、中文 / English 翻译、无障碍、截图、上手教程与错误提示。
- **性能与驱动**：改进波形渲染、稀疏索引、解码调度，或接入新的硬件驱动。

发现问题请在 [Issues](https://github.com/listentodella/sigpilot/issues) 中报告。建议包含 **版本/提交、系统、设备、复现步骤、预期与实际行为、截图及日志**；分享前请移除日志或采集中的敏感信息。

提交较大的新驱动或架构调整前，先开 issue 描述目标和验证方法；小修复、测试与文档欢迎直接发 PR。提交时请说明变更与实际运行的检查，避免将本机生成物、厂商固件或私人采集带入仓库。

### 桌面开发与检查

除 Node.js/pnpm 外，桌面构建需要 stable Rust、对应系统的 [Tauri 前置依赖](https://v2.tauri.app/start/prerequisites/)，以及原生解码器构建环境：

| 平台 | 原生解码器工具与依赖 |
| --- | --- |
| Windows | MSVC（Tauri）＋ MSYS2 UCRT64（GCC、CMake、Ninja、pkg-config、GLib、Python、jq） |
| Linux | C/C++ 编译器、CMake、Ninja、pkg-config、GLib / Python 开发库、jq，另需 GTK/WebKit 等 Tauri 系统依赖 |
| macOS | Xcode Command Line Tools、CMake、Ninja、pkg-config、GLib、Python、jq |

```bash
pnpm tauri dev

# 提交前按改动范围运行检查
cargo test --workspace
node --experimental-strip-types --test tests/*.test.ts
pnpm build
```

首次本地桌面开发会准备原生资源；后续资源不变时复用。发布包直接使用随包资源。CI 将原生运行时与客户端构建分离，并缓存已验证的运行时包，详情见 [构建与发布说明](.github/workflows/README.md)。波形性能测试见 [性能自测](docs/performance-self-test.md)。

### 代码从哪里开始读？

| 目录 | 职责 |
| --- | --- |
| `src` | React 工作台、波形 Canvas、解码气泡与设置 |
| `src-tauri` | 桌面窗口、系统集成、命令与事件适配 |
| `crates/sigpilot-core` | 设备驱动、采集、协议与 sidecar 适配 |
| `crates/sigpilot-cli` | 无头多品牌 CLI（`sigpilot`）、`sigpilot serve` 远程常驻服务、内置 Agent Skill 与 HLA 注册表 |
| `crates/sigpilot-remote` | 局域网 / VPN 远程工作台 HTTP 服务、多客户端协同、会话控制权与硬件采集锁 |
| `crates/sigpilot-graph` | 稀疏边沿索引、视口帧与分析缓存 |
| `crates/sigpilot-waveform` | 波形 tile 与测量计算 |
| `crates/sigpilot-file` | `.sigcap` / `.sal` / `.pxl` / `.pxcap` / `.vcd` / `.sr` 读写与导出 |
| `native` / `vendor` | 原生解码 sidecar、兼容运行时与第三方源代码 |
| `tests` / `testdata` | 前端逻辑回归与解码 fixture |

## 项目身份与许可证

SigPilot 是独立的、受 Saleae Logic 2 交互体验启发的爱好者项目，与 Saleae LLC 没有隶属或认可关系。项目使用部分公开发布的 Saleae Analyzer SDK/解码器源代码，并保留其许可证；不是官方 Logic 2 客户端。与 SignalPilot 数据平台或 Seica PILOT 系统也无关联。

Rust workspace 声明为 `MIT OR Apache-2.0`；第三方解码器、固件及资源遵循各自许可证。Sigrok/PXView 解码部分作为 **GPL-2.0-or-later sidecar** 独立分发，具体见 [许可证](native/sigrok-analyzer-sidecar/LICENSE)。进程隔离不替代许可证义务，分发时需保留适用的源码和许可说明。

<details>
<summary>从 PXLogic Studio 改名的兼容说明</summary>

产品名已改为 **SigPilot**，因为工作台不再只面向单一硬件。产品环境变量使用 `SIGPILOT_*`，旧 `PXLOGIC_*` 名称仍兼容并给出弃用提示；前端持久化键从 `pxlogic.*` 迁移到 `sigpilot.*`。

`.pxcap` / `.pxl` 格式、`pxlogic.decoder.*` sidecar 协议标识，以及 PXLogic 硬件驱动命名保持不变。详见 [改名记录](docs/rename-plan.md)。历史 `logic2-bridge` 已迁出为独立项目，不属于当前工作台构建。

</details>
