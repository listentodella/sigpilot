# 寄存器数据来源

## QST

QST 代码和配套寄存器表来自 QST Sensor Decoders 0.5.0。保留 Copyright (c) 2026 Qst 及 [MIT 许可](LICENSE-QST.txt)。此次修改了入口文件，增加 I3C 和 IBI 处理，原有 I²C / SPI 解码模块与寄存器 JSON 保持原样。I3C 适配参考 QMI8660 Rev B §17.5、QMI8658BJ Rev A §14.4。原始厂商手册未随包分发。

## Bosch、TDK 和 ST

本扩展的 maps 由 [register-yaml-library 的传感器定义](https://github.com/listentodella/register-yaml-library/tree/305fb97f792f61480f2549f277313469f670e94f/sensors/imu) 生成。每份 JSON 带有原文件 SHA-256、手册来源和版本。包内未包含原版 PDF 或厂商驱动。以下摘录自[该版本的数据声明](https://github.com/listentodella/register-yaml-library/blob/305fb97f792f61480f2549f277313469f670e94f/NOTICE.md)。

## Bosch BMI323 Sensor

`sensors/imu/bosch/bmi323.yaml` 整理自 Bosch Sensortec BMI323 Datasheet，文档号 `BST-BMI323-DS000-11`，文档修订 1.5，发布日期 2025-03-27。产品页：<https://www.bosch-sensortec.com/products/motion-sensors/imus/bmi323/>。

本仓库不分发原始 PDF，只提供寄存器地址、访问属性、复位值和位域等事实的结构化整理。Bosch Sensortec 文档未在现有资料中声明开源许可证或明确的再分发条款，因此该 YAML 不按仓库的 MIT 许可授权；使用者应自行确认其使用和再分发符合原始文档条款。Bosch、Bosch Sensortec 和 BMI323 是其各自权利人的名称或商标。

## TDK InvenSense ICM-45608 Sensor

`sensors/imu/tdk/icm45608.yaml` 根据 TDK InvenSense ICM-45608 Datasheet（DS-000595，修订 1.1，第 13–23 章）整理。原厂文档版权属于 InvenSense，未随库分发。此寄存器数据不按仓库的 MIT 许可授权。

## TDK InvenSense ICM-42688-P Sensor

`sensors/imu/tdk/icm42688-p.yaml` 整理自 ICM-42688-P Datasheet，文档号 `DS-000347`，修订 1.2，发布日期 2020-04-19。产品页：<https://invensense.tdk.com/products/motion-tracking/6-axis/icm-42688-p/>。

寄存器地址和位域还使用 Zephyr 的 Apache-2.0 `icm4268x_reg.h` 做了交叉核对，但厂商手册仍是寄存器语义、复位值和访问属性的事实来源。本仓库不分发原始 PDF；TDK InvenSense 文档未在现有资料中声明开源许可证或明确的再分发条款，因此该 YAML 不按仓库的 MIT 许可授权。TDK、InvenSense 和 ICM-42688-P 是其各自权利人的名称或商标。

## STMicroelectronics LSM6DSV Sensor

`sensors/imu/st/lsm6dsv.yaml` 整理自 LSM6DSV Datasheet，文档号 `DS13476`，Rev 5，发布日期 2023-08。产品页：<https://www.st.com/en/mems-and-sensors/lsm6dsv.html>。

地址、位域和分页结构使用 STMicroelectronics 标准 C 驱动 `lsm6dsv_reg.h` 交叉核对；该驱动随 ST MEMS 标准 C 驱动组件按 BSD-3-Clause 提供。厂商手册仍是访问属性、复位值和寄存器语义的事实来源。本仓库不分发原始 PDF；STMicroelectronics 文档未在现有资料中声明开源许可证或明确的再分发条款，因此该 YAML 不按仓库的 MIT 许可授权。STMicroelectronics 和 LSM6DSV 是其各自权利人的名称或商标。
