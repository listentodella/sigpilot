"""Deterministic synthetic bus waveforms. No HLA modules are used here."""
from pathlib import Path
from struct import pack

SAMPLES = (4096, -2048, 1024, 8192, -4096, 0)
LE = pack('<6h', *SAMPLES)
BE = pack('>6h', *SAMPLES)
ST = pack('<6h', *SAMPLES[3:], *SAMPLES[:3])

# direction, subaddress, bytes after subaddress and any read latency
CASES = {
    'QMI8660': [('R',2,bytes([6])), ('W',0x37,bytes([2])), ('W',0x39,bytes([7])),
                ('R',0x60,pack('<7h',16384,-16384,1,8192,-8192,16384,256)), ('R',0x58,bytes([64,2]))],
    'QMI8658': [('R',0,bytes([5])), ('W',3,bytes([0x26])), ('R',0x35,LE[:6])],
    'QMA6100P': [('R',0,bytes([0x90])), ('W',15,bytes([4])), ('R',1,LE[:6])],
    'QMA6101T': [('R',0,bytes([0xA1])), ('W',15,bytes([4])), ('R',1,LE[:6])],
    'BMI323': [
        ('R', 0, b'\x43\xa5'), ('W', 0x20, bytes([0x28, 0x70, 0x28, 0x70])),
        ('R', 3, LE + b'\x00\x02'), ('W', 0x41, bytes([2, 0])), ('R', 0x42, bytes(4)),
    ],
    'ICM-42688-P': [
        ('R', 0x75, b'\x47'), ('W', 0x4F, bytes([0x46, 0x26])), ('R', 0x1F, BE),
        ('W', 0x76, b'\x01'), ('R', 3, b'\x00'), ('W', 0x76, b'\x00'),
        ('W', 0x4C, b'\x20'), ('R', 0x1F, LE),
    ],
    'ICM-45608': [
        ('R', 0x72, b'\x81'), ('W', 0x1B, bytes([0x26, 0x36])), ('R', 0, LE),
        ('W', 0x7C, bytes([0xA2, 0x67, 2])), ('R', 0, BE),
        ('W', 0x7C, bytes([0xA2, 0x67])), ('R', 0x7E, b'\x02'),
    ],
    'LSM6DSV': [
        ('R', 0x0F, b'\x70'), ('W', 0x15, b'\x02'), ('W', 0x17, b'\x02'), ('R', 0x22, ST),
        ('W', 1, b'\x80'), ('R', 4, b'\x08'), ('W', 1, b'\x00'),
        ('R', 0x78, b'\x10'+LE[:6]+b'\x0a'+LE[6:]),
    ],
}


class VCD:
    def __init__(self, names, initial):
        self.lines = ['$timescale 100 ns $end', '$scope module synthetic $end']
        self.ident = 'abcd'[:len(names)]
        for ident, label in zip(self.ident, names):
            self.lines.append('$var wire 1 %s %s $end' % (ident, label))
        self.lines.extend(['$upscope $end', '$enddefinitions $end'])
        self.t = 0
        self.last = [None]*len(names)
        self.levels(*initial)

    def levels(self, *values, ticks=8):
        if self.last != values:
            self.lines.append('#%d' % self.t)
            for i, value in enumerate(values):
                if value != self.last[i]:
                    self.lines.append(str(value) + self.ident[i])
            self.last = values
        self.t += ticks

    def save(self, path):
        path.write_text('\n'.join(self.lines + ['#%d' % self.t, '']), encoding='ascii')


class I2C(VCD):
    def __init__(self, target):
        super().__init__(['SCL','SDA'], [1,1])
        self.target = target

    def start(self):
        self.levels(1,1)
        self.levels(1,0)
        self.levels(0,0)

    def byte(self, x, nack=False):
        for bit in [int(n) for n in format(x, '08b')] + [int(nack)]:
            self.levels(0,bit)
            self.levels(1,bit, ticks=16)
            self.levels(0,bit)

    def transfer(self, op, reg, data):
        self.start()
        self.byte(self.target << 1)
        self.byte(reg)
        if op == 'R':
            self.levels(0,1)
            self.start()
            self.byte((self.target << 1) | 1)
        for i, b in enumerate(data):
            self.byte(b, op == 'R' and i == len(data)-1)
        self.levels(0,0)
        self.levels(1,0)
        self.levels(1,1,ticks=320)


class SPI(VCD):
    def __init__(self):
        super().__init__(['SCLK','MOSI','MISO','CS'], [0,0,0,1])

    def transfer(self, op, reg, data):
        read = op == 'R'
        self.levels(0,0,0,0)
        for tx, rx in [(reg | (128 if read else 0), 0)] + [(0, v) if read else (v, 0) for v in data]:
            for bit in reversed(range(8)):
                a, b = (tx >> bit) & 1, (rx >> bit) & 1
                self.levels(0,a,b,0)
                self.levels(1,a,b,0)
                self.levels(0,a,b,0)
        self.levels(0,0,0,1,ticks=320)


def generate(folder):
    folder.mkdir(exist_ok=True, parents=True)
    for name, operations in CASES.items():
        for bus in ('i2c', 'spi'):
            target = 0x12 if name.startswith('QMA') else 0x6B if name.startswith(('QMI','LSM')) else 0x68
            wave = I2C(target) if bus == 'i2c' else SPI()
            for op, reg, data in operations:
                if name == 'BMI323' and op == 'R':
                    data = (b'\xd0\x0d' if bus == 'i2c' else b'\xd0') + data
                wave.transfer(op, reg, data)
            wave.save(folder / (name + '-' + bus + '.vcd'))


if __name__ == '__main__':
    generate(Path.cwd() / 'examples')
