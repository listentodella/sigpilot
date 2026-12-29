"""Transport-independent device state. One instance per I2C target or SPI CS."""
import json
from functools import lru_cache
from pathlib import Path


@lru_cache(maxsize=4)
def register_map(sensor):
    path = Path(__file__).parent / 'maps' / (sensor + '.json')
    return json.loads(path.read_bytes())


def extract(field, value):
    width = field['high'] - field['low'] + 1
    return (value >> field['low']) & ((1 << width) - 1)


def lookup(table, page, addr):
    return table['pages'].get(page, {}).get(str(addr))


class Device:
    main = 'BANK0'
    order_default = 'little'
    fifo = None
    # sensor -> (first register, number of 16-bit words)
    streams = {}
    # configuration register -> (sensor, field name, full-scale codes)
    scales = {}
    invalid_min = False

    def __init__(self, assume_reset=False, spi2=False):
        self.table = register_map(self.sensor)
        self.width = self.table['width']
        self.spi2 = spi2
        self.reset('assumed' if assume_reset else None)

    def reset(self, source='reset'):
        self.page = 'SPI2' if self.spi2 else self.main
        self.pointer = None
        self.order = self.order_default
        self.order_source = 'default'
        self.count_order = self.order
        self.scale = {}
        if source:
            for addr in self.scales:
                self.set_scale(addr, lookup(self.table, self.main, addr)['reset'], source)

    def set_scale(self, addr, value, source):
        sensor, field_name, codes = self.scales[addr]
        reg = lookup(self.table, self.main, addr)
        field = next(f for f in reg['fields'] if f['name'] == field_name)
        code = extract(field, value)
        full_scale = codes.get(code)
        self.scale[sensor] = (full_scale, source if full_scale else 'reserved')

    def observe(self, addr, value, read, notes):
        if self.page == self.main and addr in self.scales:
            self.set_scale(addr, value, 'read' if read else 'write')
            sensor = self.scales[addr][0]
            if not self.scale[sensor][0]:
                notes.append('量程编码保留，暂停该传感器的单位换算')

    def locations(self, addr, read, notes):
        return [(self.page, addr)]

    def advance(self, addr):
        if self.page == self.main and addr == self.fifo:
            return addr
        return addr + 1

    def multiplier(self, sensor, full):
        return full / 32768

    def samples(self, words, out, notes):
        """Join only complete consecutive words from this transfer, never across reads."""
        labels = []
        if self.page != self.main and not self.spi2:
            return labels
        for sensor, (start, count) in self.streams.items():
            size = 2 // self.width
            if not any(start <= a < start + count*size for a in words):
                continue
            out['byte_order'] = self.order
            out['order_source'] = self.order_source
            vals = []
            for i in range(count):
                addr = start + i*size
                if not all(a in words for a in range(addr, addr+size)):
                    vals.append(None)
                    continue
                raw = b''.join(words[a] for a in range(addr, addr+size))
                vals.append(int.from_bytes(raw, self.order, signed=True))
            if sensor == 'temp':
                if vals[0] is None:
                    continue
                out['temp_raw'] = vals[0]
                if vals[0] == -32768 and self.invalid_min:
                    notes.append('温度样本无效')
                    continue
                divisor, offset = self.temperature
                out['temp_c'] = round(vals[0]/divisor + offset, 5)
                labels.append('%g °C' % out['temp_c'])
                continue
            if any(v is not None for v in vals):
                labels.append(self.axes(sensor, vals, out, notes))
        return labels

    def axes(self, sensor, vals, out, notes):
        full, source = self.scale.get(sensor, (None, 'unknown'))
        unit = 'g' if sensor == 'accel' else 'dps'
        if self.spi2:
            full, source = None, 'OIS'
        out[sensor + '_scale_source'] = source
        if full:
            out[sensor + '_range_' + unit] = full
        text = []
        for axis, raw in zip('xyz', vals):
            name = sensor + '_' + axis
            if raw is None:
                text.append('—')
                continue
            out[name + '_raw'] = raw
            if raw == -32768 and self.invalid_min:
                notes.append(name + ' 无效样本 0x8000')
                text.append('无效')
            elif full:
                scaled = round(raw * self.multiplier(sensor, full), 7)
                out[name + '_' + unit] = scaled
                text.append('%.6g' % scaled)
            else:
                text.append(str(raw))
        return '%s [%s] %s%s' % (sensor, ', '.join(text), unit if full else 'raw',
                                 ' (假定复位量程)' if source == 'assumed' and full else '')


class Bmi323(Device):
    sensor = 'BMI323'
    main = 'UI'
    fifo = 0x16
    invalid_min = True
    streams = {'accel': (3, 3), 'gyro': (6, 3), 'temp': (9, 1)}
    temperature = (512, 23)
    scales = {
        0x20: ('accel', 'acc_range', dict(enumerate([2, 4, 8, 16]))),
        0x21: ('gyro', 'gyr_range', dict(enumerate([125, 250, 500, 1000, 2000]))),
    }

    def reset(self, source='reset'):
        super().reset(source)
        self.ext = None

    def locations(self, addr, read, notes):
        if addr == 0x42:
            if self.ext is not None:
                return [('EXTENDED', self.ext)]
            notes.append('缺少 FEATURE_DATA_ADDR')
        return [('UI', addr)]

    def observe(self, addr, value, read, notes):
        super().observe(addr, value, read, notes)
        if addr == 0x41:
            self.ext = value & 0x7FF
        elif addr == 0x42 and self.ext is not None:
            self.ext += 1
        else:
            self.ext = None
        if not read and addr == 0x7E and value == 0xDEAF:
            self.reset()

    def advance(self, addr):
        return addr if addr == 0x42 else super().advance(addr)


TDK_ACCEL = [16, 8, 4, 2]
TDK_GYRO = [2000, 1000, 500, 250, 125, 62.5, 31.25, 15.625]


class Icm42688p(Device):
    sensor = 'ICM-42688-P'
    order_default = 'big'
    fifo = 0x30
    streams = {'accel': (0x1F, 3), 'gyro': (0x25, 3), 'temp': (0x1D, 1)}
    temperature = (132.48, 25)
    scales = {
        0x50: ('accel', 'ACCEL_FS_SEL', dict(enumerate(TDK_ACCEL))),
        0x4F: ('gyro', 'GYRO_FS_SEL', dict(enumerate(TDK_GYRO))),
    }

    def reset(self, source='reset'):
        super().reset(source)
        self.invalid_min = True

    def locations(self, addr, read, notes):
        return [('BANK0' if addr == 0x76 else self.page, addr)]

    def observe(self, addr, value, read, notes):
        super().observe(addr, value, read, notes)
        if addr == 0x76:
            self.page = 'BANK%d' % (value & 7)
            if self.page not in self.table['pages']:
                notes.append(self.page + ' 无寄存器定义')
        elif self.page == self.main:
            if addr == 0x4C:
                self.order = 'big' if value & 16 else 'little'
                self.order_source = 'INTF_CONFIG0'
                self.count_order = 'big' if value & 32 else 'little'
                self.invalid_min = not (value & 0x80)
            elif addr == 0x11 and value & 1 and not read:
                self.reset()


class Icm45608(Device):
    sensor = 'ICM-45608'
    fifo = 0x14
    streams = {'accel': (0, 3), 'gyro': (6, 3), 'temp': (12, 1)}
    temperature = (128, 25)
    scales = {
        0x1B: ('accel', 'ACCEL_UI_FS_SEL', dict(enumerate(TDK_ACCEL, 1))),
        0x1C: ('gyro', 'GYRO_UI_FS_SEL', dict(enumerate(TDK_GYRO, 1))),
    }
    bases = {'IPREG_BAR': 0xA000, 'IPREG_TOP1': 0xA200, 'IPREG_SYS1': 0xA400,
             'IPREG_SYS2': 0xA500, 'IMEM_SRAM': 0, 'IMEM_SRAM_APEX': 0, 'IMEM_SRAM_STC': 0}

    def reset(self, source='reset'):
        super().reset(source)
        self.indirect = None
        self.high = None

    def locations(self, addr, read, notes):
        if addr == 0x7E:
            if self.indirect is None:
                notes.append('缺少完整 IREG 地址')
            else:
                matches = [(p, self.indirect - base) for p, base in self.bases.items()
                           if lookup(self.table, p, self.indirect - base)]
                if len(matches) > 1:
                    notes.append('SRAM 地址有多个定义，列出所有候选')
                return matches or [('IREG', self.indirect)]
        return [('BANK0', addr)]

    def observe(self, addr, value, read, notes):
        super().observe(addr, value, read, notes)
        if addr == 0x7C:
            self.high, self.indirect = value, None
        elif addr == 0x7D:
            self.indirect = None if self.high is None else (self.high << 8) | value
        elif addr == 0x7E and self.indirect is not None:
            if self.indirect == 0xA267:
                self.order = 'big' if value & 2 else 'little'
                self.order_source = 'SREG_CTRL'
                self.count_order = self.order
            self.indirect = (self.indirect + 1) & 0xFFFF
            self.high = self.indirect >> 8
        elif addr == 0x7F and value & 2 and not read:
            self.reset()


class Lsm6dsv(Device):
    sensor = 'LSM6DSV'
    main = 'UI'
    fifo = 0x78
    streams = {'gyro': (0x22, 3), 'accel': (0x28, 3), 'temp': (0x20, 1)}
    temperature = (256, 25)
    scales = {
        0x17: ('accel', 'FS_XL', dict(enumerate([2, 4, 8, 16]))),
        0x15: ('gyro', 'FS_G', {0: 125, 1: 250, 2: 500, 3: 1000, 4: 2000, 12: 4000}),
    }

    def multiplier(self, sensor, full):
        # DS13476 Table 3. Nominal sensitivity differs from FS/32768.
        return 0.000061 * (full / 2) if sensor == 'accel' else 0.004375 * (full / 125)

    def reset(self, source='reset'):
        super().reset(source)
        self.increment = True
        self.advanced_page = 0
        self.advanced_addr = None
        self.page_rw = 0

    def locations(self, addr, read, notes):
        if not self.spi2 and addr == 1:
            return [('UI', addr)]
        if self.page == 'EMBEDDED' and addr == 9:
            if self.advanced_addr is not None and self.page_rw == (0x20 if read else 0x40):
                return [('EMB_ADV_PAGE%d' % self.advanced_page, self.advanced_addr)]
            notes.append('缺少匹配的 PAGE_RW 或 PAGE_ADDRESS')
        return [(self.page, addr)]

    def observe(self, addr, value, read, notes):
        super().observe(addr, value, read, notes)
        if self.spi2:
            return
        if addr == 1:
            if not read and value & 4:
                self.reset()
                return
            self.page = ('UI', 'SENSOR_HUB', 'EMBEDDED', 'UNKNOWN')[value >> 6]
            if self.page == 'UNKNOWN':
                notes.append('两个分页选择位同时置位')
        elif self.page == 'UI' and addr == 0x12:
            self.increment = bool(value & 4)
            if not read and value & 1:
                self.reset()
        elif self.page == 'EMBEDDED':
            if addr == 2:
                self.advanced_page = value >> 4
            elif addr == 8:
                self.advanced_addr = value
            elif addr == 9 and self.advanced_addr is not None and self.page_rw == (0x20 if read else 0x40):
                self.advanced_addr = (self.advanced_addr + 1) & 255
            elif addr == 0x17:
                self.page_rw = value & 0x60

    def advance(self, addr):
        return addr + 1 if self.increment else addr
