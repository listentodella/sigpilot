# IMU Register Decoders 0.2.0

SigPilot 桌面端和 CLI 默认提供八款芯片的寄存器解码。运行时使用包内的 Python 和 JSON，无需联网、安装 PyYAML 或手动导入扩展。

## 桌面端

1. 打开采集文件或设备标签。在「解码器」点 ＋，先添加 **Saleae Native** 下的 **I2C**、**SPI** 或 **I3C**。
2. 再点 ＋，在 **Extension** 分组选择型号，例如 **QMI8658**。在 **Input Analyzer** 中选择刚才添加的分析器并保存。悬停看详情，单击固定卡片，双击放大。
3. 远程设备使用远端主机提供的扩展。请同步升级运行 `sigpilot serve` 的主机并重新连接。

旧版用户请检查 `sigpilot hla list --json` 中的路径。同名且入口一致的用户安装优先。若曾手动安装 QST 0.5.0 或 IMU 0.1.0，请备份自定义改动后卸载对应的旧别名，重新启动桌面端。通过桌面端导入的外部副本可在「扩展」面板停用。内置扩展可在同一面板启用或停用。

## 合成波形

如需示例，在 [SigPilot 源码](https://github.com/listentodella/sigpilot) 根目录生成 16 份 I²C / SPI 和 7 份 I3C 合成波形。

```sh
python3 -B tests/imu-hla/waveforms.py
python3 -B tests/imu-hla/i3c_waveforms.py
```

| 样例 | 通道 | 设置 |
|---|---|---|
| `*-i2c.vcd` | SCL = D0，SDA = D1 | 7 位地址，注意手动确认 SCL 与 SDA |
| `*-i3c.vcd` | SCL = D0，SDA = D1 | Saleae Native I3C，默认滤波设置 |
| `*-spi.vcd` | SCLK = D0，MOSI = D1，MISO = D2，CS = D3 | Mode 0，8 bit，MSB first，低有效 CS |

## CLI

在包含上述 `examples` 的目录运行。可替换为实际采集文件和通道。Windows 请将 `sigpilot` 换成 `sigpilot-cli.exe` 的实际路径。

```sh
sigpilot hla list
sigpilot decode examples/QMI8658-i2c.vcd --protocol i2c --scl 0 --sda 1 --hla QMI8658 --json
sigpilot decode examples/QMI8660-i3c.vcd --protocol i3c --scl 0 --sda 1 --hla QMI8660 --json
sigpilot decode examples/BMI323-i2c.vcd --protocol i2c --scl 0 --sda 1 --hla BMI323 --json
sigpilot decode examples/ICM-45608-spi.vcd --protocol spi --sclk 0 --mosi 1 --miso 2 --cs 3 --mode 0 --hla ICM-45608 --json
```

也可以把 `--hla BMI323` 换成 `--hla imu-registers --hla-entry BMI323`。需要完整记录时追加 `--out-frames result.jsonl`。`sigpilot hla remove` 只移除用户安装的副本。

## I3C 和 IBI

从生成的 `examples/QMI8660-i3c.vcd` 开始。选上游 **Saleae Native → I3C**，SCL 选 D0，SDA 选 D1，保存后再添加 **QMI8660**。第 7 帧显示主机接受地址 0x28 的 IBI 请求，第 8 帧读到 INT_STATUS0 的 FIFO 水位标志。中断配置表示允许触发的来源。状态寄存器反映后续读取时的状态，无法单凭时间顺序证明因果关系。

| 入口 | I²C / SPI | I3C SDR | IBI 解析依据 |
|---|---|---|---|
| QMI8660 | 支持 | 支持 | Rev B §17.5，无 MDB。显示 0x4C / 0x4D 的路由，关联 0x58 / 0x59 的状态。 |
| QMI8658 | 支持 | 支持 | QMI8658BJ Rev A §14.4 明确不支持 IBI。若收到此类候选帧会警告。 |
| BMI323 | 支持 | 支持 | 表 48 的 MDB 位 0、1、2 分别报告 FIFO、数据就绪、功能事件组。查看 0x0F 的具体状态。 |
| ICM-42688-P | 支持 | 支持 | BANK1 的 INTF_CONFIG6 控制 IBI 和载荷。解析 BANK4 的 INT_SOURCE8–10，关联 BANK0 的 INT_STATUS、INT_STATUS2/3。 |
| ICM-45608 | 支持 | 支持 | 保留 MDB 和附加字节，关联 INT1_STATUS0/1、INT2_STATUS0/1。引脚的使能位不作为 IBI 路由。 |
| LSM6DSV | 支持 | 支持 | INT1_CTRL 及 CTRL4 的已知路由，关联 FIFO_STATUS2、ALL_INT_SRC、STATUS_REG。 |
| QMA6100P、QMA6101T | 支持 | 未适配 | 不提供 IBI 解码。 |

- `i3c_address` 默认 Auto。通过已知 PID、SETDASA、SETAASA 或芯片 ID 读取绑定目标。跟踪 SETNEWDA、RSTDAA，按地址隔离寄存器指针、量程、分页、IBI 路由和 ENEC / DISEC 使能。两款 TDK 的手册没有给出足够的 PID 匹配信息，ENTDAA 后通常需读 WHO_AM_I。未绑定时只提示原始 IBI 候选，跳过不明目标的普通读写。
- 抓包从总线初始化之后开始时，可选实际 7 位动态地址，例如 `--hla-setting i3c_address=0x2A`。多芯片共享相同静态地址时，建议明确选择动态地址。`Any` 适合已确认的单型号总线。已识别为其他型号的 PID 会被过滤。
- `plain_start_read` 默认 `IBI candidate`。普通 START 后的读地址，在线上可能是 IBI，也可能是控制器私有读。仅当控制器确实采用这种读法时，选择 `Private read` 或追加 `--hla-setting 'plain_start_read=Private read'`，此时同样形式的 IBI 也会被当作私有读。重复 START 的读没有这个歧义。
- `i3c_daa` 展示 PID、BCR、DCR 和分配地址。`i3c_ccc` 展示命令及载荷。`i3c_register`、`i3c_sample`、`i3c_fifo` 沿用各型号的寄存器解码。`i3c_fault` 提示地址 NACK、校验或帧错误。私有写入首字节即使被底层标为 CCC，也按地址上下文区分。
- `ibi` 显示 ACK / NACK、MDB、组编号、特定中断编号及附加字节。TDK 和 ST 手册未提供完整的厂商 MDB 位映射，保留原始载荷及通用 I3C 字段。收到 ACK 后，同一设备紧接着读取的不同状态寄存器会标记 `after_ibi` 和 `status_events`。重复读取、其他寄存器事务或下一次中断会结束这次关联。
- `i3c_hdr` 保留原生 HDR-DDR 的命令、16 位数据、奇偶位、CRC 符号。未校验 HDR CRC，也未把厂商未说明的 DDR 命令映射为寄存器。未实现 HDR-TSP / TSL / BT。
- `multidrop-i3c.vcd` 包含同一次 ENTDAA 的两个目标。分别挂载 BMI323 和 QMI8660 观察。SigPilot v1.0.13 的原生分析器会把第二个应答末位报为不完整帧。HLA 只在 ENTDAA 中能重组完整 73 位且地址奇偶校验与 ACK 都通过时接受分配。

## QST 兼容性

合入 QST Sensor Decoders 0.5.0 的四个入口，保留原类名、单位、量程、FIFO 布局和 I²C / SPI 的显示格式。QST 可按型号选择 `accel_unit`、`gyro_unit`、`fifo_layout` 等原有参数。QMA6101T 示例在 Auto 下沿用原版的 14 位原始值输出。QMI8658 寄存器解释沿用旧扩展，BJ 手册用于核对 I3C 和 IBI 能力，未逐项确认其他修订版的寄存器是否兼容。

## Bosch、TDK 和 ST 的其他设置

- `i2c_address` 选择 Auto 会同时监听该芯片的两个默认 7 位地址，分别跟踪状态。也可只选一个地址。共享地址的芯片需要按实际硬件手动选择 HLA，ID 不符时会警告。
- `spi_lines` 默认 MOSI + MISO。SPI 需要 CS 和 MOSI，上游按 8 位 MSB first 输出。若只采集 MOSI，请显式选择 `MOSI only`，或使用 `--hla-setting 'spi_lines=MOSI only'`。上游可能把缺失的 MISO 填为零，选择此项会跳过读值并提示。无 CS 和三线 SPI 未支持。
- `range_policy` 默认为 `Observed only`。在看到有效量程配置读写或软复位之前，仅输出三轴有符号原始值。选择 `Assume reset` 可以采用复位量程，结果标注为假定。保留编码不换算。字节序、分页和地址自增按上电值初始化，中途开始的抓包可能缺少此前的设置，请尽量包含初始化过程。
- `interface` 仅 LSM6DSV 的 SPI 可选 `UI` 或 `SPI2`。SPI2 的 OIS 三轴输出原始值。
- `register` 包含寄存器、位域与已定义枚举。`sample` 包含同一事务内完整轴的原始值、已知量程下的 g 或 dps，以及温度 °C。`fifo` 保留 FIFO 载荷。`fault` 标示总线错误、缺少命令或载荷。每次事务的 `raw` 保留子地址或 SPI 命令之后的字节，包含 Bosch 的读空字节。指针写入用于后续读取，不独立出帧。读末字节 NACK 属正常结束。
- 详情中按位拆出的值为无符号数，采样表中的三轴数值按 16 位有符号数解释。波形采样值按标称灵敏度换算，不含标定、偏置或传感器有效性诊断。

| 型号 | I²C 地址 | ID | 解码范围 |
|---|---|---|---|
| BMI323 | 0x68 / 0x69 | 0x00 低字节 0x43 | 小端 16 位字寻址，I²C 读跳过 2 字节，SPI 命令后跳过 1 字节。支持 FEATURE_DATA_ADDR / TX 和 UI 量程。 |
| ICM-42688-P | 0x68 / 0x69 | 0x75 = 0x47 | 识别 BANK0 / 1 / 2 / 4。BANK3 无定义时保留原始值。跟踪 INTF_CONFIG0，默认大端。 |
| ICM-45608 | 0x68 / 0x69 | 0x72 = 0x81 | 直接地址、IREG 及自增、SREG_CTRL。默认小端，按实时字节序解释采样位域，保留手册寄存器名称。量程码 0 保留。重叠 SRAM 地址列出所有候选。 |
| LSM6DSV | 0x6A / 0x6B | 0x0F = 0x70 | UI、SPI2、EMBEDDED、SENSOR_HUB、3 个高级功能页和 IF_INC。使用 DS13476 表 3 的标称灵敏度。 |

## 验证边界

样例是合成波形，尚未经过真实 I3C 和 IBI 抓包验证。BMI323 示例的第一组采样应为加速度 `[1, -0.5, 0.25] g`，角速度 `[125, -62.5, 0] dps`，温度 24 °C。ICM 样例在切换字节序前后应解出相同三轴值。LSM6DSV 的标称灵敏度不同，示例 X 轴为 0.999424 g。

LSM6DSV 支持从 0x78 起连续读取的完整 7 字节 FIFO 记录，识别 TAG，并给出未压缩陀螺仪和加速度计的原始三轴。其余 FIFO 载荷按原始字节保留。未实现压缩、跨事务 FIFO 拼接、BMI323 自动切换的备用量程、FSYNC 标记还原或硬件时序检查。数据来源与厂商声明见 [NOTICE.md](NOTICE.md)。
