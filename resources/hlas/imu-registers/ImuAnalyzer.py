"""SigPilot HLA entry points and framing for 7-bit I2C / I3C SDR / 8-bit SPI with CS."""
from sigpilot.analyzers import AnalyzerFrame, ChoicesSetting, HighLevelAnalyzer

from imu_i3c import I3cInput, I3C_RESULTS
from imu_devices import Bmi323, Icm42688p, Icm45608, Lsm6dsv
from imu_transfer import decode_transfer, hexdata


def octet(value):
    if isinstance(value, (bytes, bytearray, tuple, list)) and len(value) == 1:
        value = value[0]
    if isinstance(value, int) and 0 <= value <= 255:
        return int(value)
    return None


class ImuHla(I3cInput, HighLevelAnalyzer):
    result_types = {kind: {'format': '{{data.summary}}'} for kind in ('register', 'sample', 'fifo', 'fault')}
    result_types.update(I3C_RESULTS)
    spi_lines = ChoicesSetting(label='SPI 数据线', choices=['MOSI + MISO', 'MOSI only'])
    range_policy = ChoicesSetting(label='量程来源', choices=['Observed only', 'Assume reset'])
    i2c_address = ChoicesSetting(label='I²C 地址', choices=['Auto', '0x68', '0x69'])
    addresses = (0x68, 0x69)

    def __init__(self):
        self.devices = {}
        self.i2c = None
        self.spi = None
        self.start = None

    def device(self, target):
        if target not in self.devices:
            spi2 = target is None and getattr(self, 'interface', 'UI') == 'SPI2'
            self.devices[target] = self.model(self.range_policy == 'Assume reset', spi2)
        return self.devices[target]

    def fault(self, start, end, issue, data, target=None):
        out = dict(sensor=self.model.sensor, bus='SPI' if target is None else 'I2C',
                   summary=issue, raw=hexdata(data), _severity='error')
        if target is not None:
            out['i2c_address'] = target
        return AnalyzerFrame('fault', start, end, out)

    def finish_i2c(self, end):
        segment, self.i2c = self.i2c, None
        if not segment:
            return None
        target, read, start, data, errors, nacks = segment
        state = self.device(target)
        if nacks and (not read or nacks != [len(data)-1]):
            errors.append('数据 NACK')
        if errors:
            state.pointer = None
            return self.fault(start, end, ' · '.join(dict.fromkeys(errors)), data, target)
        if not read:
            if not data:
                return None
            state.pointer = data[0]
            if len(data) == 1:
                return None  # pointer-only phase, typically followed by repeated START
            data = data[1:]
        kind, decoded = decode_transfer(state, 'I2C', state.pointer, read, data, target)
        return AnalyzerFrame(kind, start, end, decoded)

    def finish_spi(self, end):
        segment, self.spi = self.spi, None
        if segment is None:
            return None
        start, tx, rx, errors = segment
        if errors or not tx or tx[0] is None:
            return self.fault(start, end, 'SPI 帧错误或缺少 8 位 MOSI 命令', [])
        read = bool(tx[0] & 128)
        if read and self.spi_lines == 'MOSI only':
            return self.fault(start, end, '未采集 MISO，跳过读取结果', [tx[0]])
        data = (rx if read else tx)[1:]
        if None in data:
            return self.fault(start, end, 'SPI 数据不完整，检查 MOSI / MISO 与字长', [tx[0]])
        kind, decoded = decode_transfer(self.device(None), 'SPI', tx[0] & 127, read, data)
        return AnalyzerFrame(kind, start, end, decoded)

    @property
    def i3c_sensor(self):
        return self.model.sensor

    def i3c_transfer(self, state, addr, reg, read, data):
        if state.device is None:
            state.device = self.model(self.range_policy == 'Assume reset')
        kind, out = decode_transfer(state.device, 'I3C', reg, read, data)
        state.pointer = state.device.pointer
        return kind, out, out.get('registers', [])

    def decode(self, frame):
        if self.is_i3c(frame):
            return self._i3c.feed(frame)
        kind, data = frame.type.lower(), frame.data
        if kind == 'start':
            result = self.finish_i2c(frame.start_time)
            self.start = frame.start_time
            return result
        if kind == 'address':
            target = octet(data.get('address'))
            accepted = self.addresses if self.i2c_address == 'Auto' else (int(self.i2c_address, 16),)
            if target not in accepted:
                self.i2c = None
                return None
            errors = ['地址 NACK'] if data.get('ack') is False else []
            begin = self.start if self.start is not None else frame.start_time
            self.i2c = (target, bool(data.get('read')), begin, [], errors, [])
        elif kind == 'data' and self.i2c:
            _, _, _, payload, errors, nacks = self.i2c
            byte = octet(data.get('data'))
            if byte is None:
                errors.append('I²C 字节不完整')
            else:
                payload.append(byte)
                if data.get('ack') is False:
                    nacks.append(len(payload)-1)
        elif kind == 'stop':
            self.start = None
            return self.finish_i2c(frame.end_time)
        elif kind == 'enable':
            self.spi = (frame.start_time, [], [], [])
        elif kind == 'result' and self.spi:
            self.spi[1].append(octet(data.get('mosi')))
            self.spi[2].append(octet(data.get('miso')))
        elif kind == 'disable':
            return self.finish_spi(frame.end_time)
        elif kind == 'error':
            if self.spi:
                self.spi[3].append('error')
            if self.i2c:
                self.i2c[4].append('I²C 总线错误')
        return None


class Bmi323Hla(ImuHla):
    model = Bmi323


class Icm42688pHla(ImuHla):
    model = Icm42688p


class Icm45608Hla(ImuHla):
    model = Icm45608


class Lsm6dsvHla(ImuHla):
    model = Lsm6dsv
    addresses = (0x6A, 0x6B)
    i2c_address = ChoicesSetting(label='I²C 地址', choices=['Auto', '0x6A', '0x6B'])
    interface = ChoicesSetting(label='SPI 接口', choices=['UI', 'SPI2'])
