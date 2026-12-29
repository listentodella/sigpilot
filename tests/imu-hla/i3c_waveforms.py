"""I3C SDR wire vectors independent of the decoder, SCL = D0, SDA = D1."""

from pathlib import Path
from waveforms import I2C


def odd(value):
    return 1 ^ (bin(value).count("1") & 1)


class SDR(I2C):
    def __init__(self):
        super().__init__(0)

    def header(self, address, read=False, nack=False):
        self.levels(0, 1)
        self.start()
        self.byte(address * 2 + int(read), nack)

    def first(self, address, read=False, nack=False):
        self.start()
        self.byte(address * 2 + int(read), nack)

    def end(self):
        self.levels(0, 0)
        self.levels(1, 0)
        self.levels(1, 1, ticks=128)

    def put(self, data):
        for b in data:
            self.byte(b, odd(b))

    def get(self, data):
        for i, b in enumerate(data):
            self.byte(b, i + 1 < len(data))

    def ccc(self, cmd, payload=(), address=None, read=False):
        self.first(0x7E)
        self.put([cmd])
        if address is not None:
            self.header(address, read)
        (self.get if read else self.put)(payload)
        self.end()

    def daa(self, pid, bcr, dcr, new):
        self.first(0x7E)
        self.put([7])
        self.response(pid, bcr, dcr, new)
        self.header(0x7E, True, True)
        self.end()

    def response(self, pid, bcr, dcr, new):
        self.header(0x7E, True)
        for byte in bytes.fromhex(pid) + bytes([bcr, dcr]):
            for bit in map(int, format(byte, "08b")):
                self.levels(0, bit)
                self.levels(1, bit, ticks=16)
                self.levels(0, bit)
        self.byte(new * 2 + odd(new))

    def private(self, addr, reg, data, read=True):
        self.first(0x7E)
        self.header(addr)
        self.put([reg])
        if read:
            self.header(addr, True)
            self.get(data)
        else:
            self.put(data)
        self.end()

    def ibi(self, addr, data=(), nack=False):
        self.first(addr, True, nack)
        self.get(data)
        self.end()


# Use synthetic, unknown PIDs for the two TDK parts. The decoder must wait for WHO_AM_I.
VECTORS = {
    "BMI323": ("077010430000", 6, 0xEF, 0, 0x43, [0x81], 0x0F, [0, 0, 0, 0x40]),
    "ICM-42688-P": ("123400000001", 0x26, 0, 0x75, 0x47, [0x11], 0x2D, [4]),
    "ICM-45608": ("123400000002", 0x26, 0, 0x72, 0x81, [0x12, 0x55], 0x19, [4, 0]),
    "LSM6DSV": ("02080070120B", 7, 0x44, 0x0F, 0x70, [0x01], 0x1C, [128]),
    "QMI8660": ("086E06020001", 2, 0, 2, 6, [], 0x58, [64, 0]),
    "QMI8658": ("086E00051000", 0, 0, 0, 5, None, None, None),
}

CONFIG = {
    "BMI323": [(0x3B, [0, 0x30])],
    "ICM-42688-P": [(0x76, [4]), (0x4F, [4]), (0x76, [0])],
    "ICM-45608": [(0x1B, [0x26, 0x36])],
    "LSM6DSV": [(0x0D, [8])],
    "QMI8660": [(0x4C, [64, 0])],
    "QMI8658": [(0x03, [0x26])],
}


def example(name):
    pid, bcr, dcr, reg, who, payload, status, values = VECTORS[name]
    s = SDR()
    a = 0x28
    s.daa(pid, bcr, dcr, a)
    s.ccc(0x8E, [bcr], a, True)
    s.private(a, reg, ([0, 0, who, 0] if name == "BMI323" else [who]))
    for addr, config in CONFIG[name]:
        s.private(a, addr, config, False)
    if name == "QMI8658":
        s.private(a, 0x35, [0, 16, 0, 248, 0, 4])
    else:
        s.ccc(0x80, [1], a)
        s.ibi(a, payload)
        s.private(a, status, values)
        s.ibi(a, nack=True)
        s.ccc(0x81, [1], a)
    s.ccc(0x88, [0x54], a)
    s.private(0x2A, reg, ([1, 2, who, 0] if name == "BMI323" else [who]))
    s.ccc(6)
    return s


def multidrop():
    s = SDR()
    s.first(0x7E)
    s.put([7])
    s.response("077010430000", 6, 0xEF, 0x28)
    s.response("086E06020001", 2, 0, 0x2A)
    s.header(0x7E, True, True)
    s.end()
    s.ccc(0, [1])
    s.ibi(0x28, [0x02])
    s.ibi(0x2A)
    s.private(0x2A, 0x58, [0x40])
    s.private(0x28, 15, [0, 0, 0, 0x20])
    return s


def generate(folder):
    folder.mkdir(exist_ok=True, parents=True)
    for name in VECTORS:
        example(name).save(folder / (name + "-i3c.vcd"))
    multidrop().save(folder / "multidrop-i3c.vcd")


if __name__ == "__main__":
    generate(Path.cwd() / "examples")
