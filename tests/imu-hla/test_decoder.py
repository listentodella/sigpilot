"""Run using the local SigPilot sidecar SDK or set SIGPILOT_HLA_SDK."""
import os
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
SDK = ROOT/'native'/'hla-analyzer-sidecar'
sys.path[:0] = [str(ROOT/'resources'/'hlas'/'imu-registers'), os.environ.get('SIGPILOT_HLA_SDK', str(SDK))]

from sigpilot.analyzers import AnalyzerFrame, configured_instance
from ImuAnalyzer import Bmi323Hla, Icm42688pHla, Icm45608Hla, Lsm6dsvHla
from imu_devices import Bmi323, Icm42688p, Icm45608, Lsm6dsv
from imu_transfer import decode_transfer, fields


def write(dev, addr, *payload):
    return decode_transfer(dev, 'SPI', addr, False, payload)[1]


def read(dev, addr, *payload):
    return decode_transfer(dev, 'SPI', addr, True, payload)[1]


def feed(hla, kind, **data):
    return hla.decode(AnalyzerFrame(kind, 0, 1, data))


def i2c(hla, target, values, read=False, nack=(), ack=True, stop=True):
    feed(hla, 'start')
    feed(hla, 'address', address=bytes([target]), read=read, ack=ack)
    for i, v in enumerate(values):
        feed(hla, 'data', data=bytes([v]), ack=i not in nack)
    if stop:
        return feed(hla, 'stop')


class Protocol(unittest.TestCase):
    def test_i2c_stop_restart_and_address_isolation(self):
        h = Icm42688pHla()
        i2c(h, 0x68, [0x76,1])
        i2c(h, 0x69, [0x75])
        i2c(h, 0x68, [3], stop=False)
        self.assertEqual(i2c(h, 0x68, [0], True, [0]).data['page'], 'BANK1')
        self.assertTrue(i2c(h, 0x69, [0x47], True, [0]).data['id_match'])
        self.assertIsNone(i2c(h, 0x30, [1,2]))

    def test_i2c_filter(self):
        h = configured_instance(Lsm6dsvHla, {'i2c_address':'0x6A'})
        self.assertIsNone(i2c(h, 0x6B, [1, 128]))
        self.assertEqual(i2c(h, 0x6A, [1, 128]).type, 'register')

    def test_i2c_nack_and_bus_error_do_not_change_range(self):
        h = Icm45608Hla()
        i2c(h, 0x68, [0x1B,0x26])
        self.assertEqual(i2c(h, 0x68, [0x1B,0x46], nack=[1]).type, 'fault')
        self.assertEqual(i2c(h, 0x68, [0x1B,0x46], ack=False).type, 'fault')
        i2c(h, 0x68, [0x1B,0x46], stop=False)
        feed(h, 'error')
        self.assertEqual(feed(h, 'stop').type, 'fault')
        i2c(h, 0x68, [0])
        self.assertEqual(i2c(h, 0x68, [0,16], True, [1]).data['accel_x_g'], 1)
        self.assertEqual(i2c(h, 0x68, [0,16], True, [0]).type, 'fault')

    def test_i2c_no_pointer(self):
        self.assertEqual(i2c(Bmi323Hla(), 0x69, [0,0,67], True, [2]).type, 'fault')

    def test_bosch_repeat_read(self):
        h = Bmi323Hla()
        i2c(h, 0x69, [0])
        for _ in range(2):
            data = i2c(h, 0x69, [0,0,67], True, [2]).data
            self.assertTrue(data['id_match'])
            self.assertNotIn('issues', data)

    def test_spi_errors(self):
        for cmd, data in [({},{}), ({'mosi':0xF5},{'mosi':0}), ({'mosi':b'\x00\x00'}, {})]:
            h = Icm42688pHla()
            feed(h, 'enable')
            feed(h, 'result', **cmd)
            feed(h, 'result', **data)
            self.assertEqual(feed(h, 'disable').type, 'fault')
        h = configured_instance(Icm42688pHla, {'spi_lines':'MOSI only'})
        feed(h, 'enable')
        feed(h, 'result', mosi=0xF5, miso=0)
        feed(h, 'result', mosi=0, miso=0)
        self.assertEqual(feed(h, 'disable').type, 'fault')

    def test_incomplete_spi_and_cs(self):
        h = Icm45608Hla()
        feed(h, 'result', mosi=1)
        self.assertIsNone(feed(h, 'disable'))
        feed(h, 'enable')
        feed(h, 'result', mosi=0x1B)
        feed(h, 'result', mosi=0x46)
        feed(h, 'error')
        self.assertEqual(feed(h, 'disable').type, 'fault')
        self.assertFalse(h.device(None).scale)

    def test_incomplete_bosch_word(self):
        d = Bmi323()
        self.assertIn('issues',write(d, 0x20, 0x38))
        self.assertFalse(d.scale)
        self.assertNotIn('accel_x_raw', read(d, 3, 0, 9))
        self.assertEqual(read(d, 0, 0)['_severity'], 'warning')


class Devices(unittest.TestCase):
    def test_all_fields(self):
        totals = [0,0]
        for cls in (Bmi323, Icm42688p, Icm45608, Lsm6dsv):
            d = cls()
            for page in d.table['pages'].values():
                for reg in page.values():
                    totals[0] += 1
                    totals[1] += len(reg['fields'])
                    for field in reg['fields']:
                        if field['reserved']:
                            continue
                        for key, label in field['values'].items():
                            actual = fields(reg, int(key) << field['low'])[field['name']]
                            self.assertEqual(actual, {'value':int(key),'label':label})
        self.assertEqual(totals, [1130,2241])

    def test_identity_warning_and_unknown_register(self):
        d = Icm42688p()
        self.assertEqual(read(d, 0x75, 0x81)['_severity'], 'warning')
        self.assertEqual(read(d, 0x7D, 3)['register'], 'UNKNOWN')

    def test_missing_reserved_and_assumed_ranges(self):
        self.assertNotIn('accel_x_g', read(Icm45608(),0,0,16))
        self.assertNotIn('accel_x_g', read(Icm45608(True),0,0,16))
        d = Icm42688p(True)
        self.assertEqual(read(d,0x1F,16,0)['accel_x_g'],2)
        self.assertEqual(read(d,0x1F,16,0)['accel_scale_source'],'assumed')
        self.assertIn('issues',write(d,0x50,0x86))
        self.assertNotIn('accel_x_g',read(d,0x1F,16,0))

    def test_invalid_samples(self):
        for d, reg, values in [(Bmi323(True), 3, [0,0,128]), (Icm42688p(True), 0x1F, [128,0])]:
            out = read(d,reg,*values)
            self.assertEqual(out['accel_x_raw'],-32768)
            self.assertNotIn('accel_x_g',out)
            self.assertTrue(out['issues'])

    def test_bank_selector_and_soft_reset(self):
        d = Icm42688p()
        for bank, addr, name in [(1,3,'SENSOR_CONFIG0'), (2,3,'ACCEL_CONFIG_STATIC2'),
                                  (4,0x40,'APEX_CONFIG1'), (3,3,'UNKNOWN'), (0,0x75,'WHO_AM_I')]:
            write(d,0x76,bank)
            self.assertEqual(read(d,addr,0)['register'],name)
        write(d,0x4C,0)
        write(d,0x11,1)
        self.assertEqual(d.order, 'big')
        self.assertEqual(d.scale['accel'], (16,'reset'))

    def test_ireg_separate_transactions_and_aliases(self):
        d = Icm45608()
        self.assertIn('issues', read(d,0x7E,1))
        write(d,0x7C,0xA2,6)
        self.assertEqual(read(d,0x7E,0)['register'], 'I2CM_COMMAND_0')
        self.assertEqual(read(d,0x7E,0)['register'], 'I2CM_COMMAND_1')
        write(d,0x7C,0,4)
        out = read(d,0x7E,1)
        self.assertEqual(len(out['registers']),2)
        self.assertIn('issues',out)
        write(d,0x7C,0xA2,0x67,2)
        self.assertEqual(read(d,0x12,1,2)['fifo_count'],258)
        write(d,0x7F,2)
        self.assertEqual(read(d,0x12,1,2)['fifo_count'],513)
        self.assertIsNone(d.indirect)

    def test_ireg_all_offsets(self):
        d = Icm45608()
        for page, base in d.bases.items():
            for offset in d.table['pages'][page]:
                addr = base + int(offset)
                write(d,0x7C,addr >> 8,addr & 255)
                options = read(d,0x7E,0)['registers']
                self.assertIn((page,int(offset)),[(r['page'],r['address']) for r in options])

    def test_st_pages(self):
        d = Lsm6dsv()
        write(d,1,64)
        self.assertEqual(read(d,2,0)['page'],'SENSOR_HUB')
        write(d,1,128)
        write(d,0x17,0x20)
        for num, addr in [(0,0x6e),(1,0x7a),(2,0)]:
            write(d,2,num*16+1)
            write(d,8,addr)
            self.assertEqual(read(d,9,0)['page'],'EMB_ADV_PAGE%d' % num)
        write(d,1,0)
        self.assertTrue(read(d,15,0x70)['id_match'])

    def test_st_no_increment_and_spi2(self):
        d = Lsm6dsv()
        write(d,0x12,0x40)
        self.assertEqual([r['address'] for r in read(d,0x22,1,2,3)['registers']], [0x22]*3)
        self.assertNotIn('gyro_x_raw', read(d,0x22,1,2))
        write(d,0x12,1)
        self.assertTrue(d.increment)
        other = configured_instance(Lsm6dsvHla, {'interface':'SPI2'})
        self.assertEqual(read(other.device(None),15,0x70)['register'],'SPI2_WHO_AM_I')
        self.assertEqual(other.device(0x6B).page,'UI')

    def test_fifo_and_bmi_reset(self):
        for d,addr in [(Bmi323(),0x16),(Icm42688p(),0x30),(Icm45608(),0x14)]:
            out = read(d,addr,1,2,3,4,5)
            self.assertEqual(out['fifo_format'],'raw')
            self.assertNotIn('registers',out)
        self.assertIn('issues',read(Lsm6dsv(),0x78,0x10,0))
        d = Bmi323()
        write(d,0x20,0x18,0x70)
        write(d,0x7e,0xaf,0xde)
        self.assertEqual(d.scale['accel'],(8,'reset'))


if __name__ == '__main__':
    unittest.main()
