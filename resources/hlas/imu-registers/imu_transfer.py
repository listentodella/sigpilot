"""Turn a complete bus operation into a waveform label and structured details."""
from imu_devices import Bmi323, Icm42688p, Icm45608, Lsm6dsv, extract, lookup


def hexdata(data):
    return ' '.join('%02X' % b for b in data)


def fields(reg, value):
    result = {}
    for f in reg['fields']:
        if f['reserved']:
            continue
        raw = extract(f, value)
        label = f['values'].get(str(raw))
        result[f['name']] = {'value': raw, 'label': label} if label else {'value': raw}
    return result


def show_register(reg, page, offset, value, width, partial=False):
    item = dict(page=page, address=offset, name=reg['name'] if reg else 'UNKNOWN',
                value=value, hex='0x%0*X' % (width * 2, value))
    if partial:
        item['partial'] = True
    if reg:
        item['access'] = reg['access']
        if 'reset' in reg:
            item['reset'] = reg['reset']
        if reg.get('read_clear'):
            item['read_clear'] = True
        if not partial:
            item['fields'] = fields(reg, value)
    return item


def fix_byte_labels(device, page, addr, item):
    # Keep the datasheet register name. For the byte's bit range use the live order.
    if page != 'BANK0' or not isinstance(device, (Icm42688p, Icm45608)):
        return
    count_start = device.fifo - 2
    if count_start <= addr < device.fifo:
        order = device.count_order
    elif any(start <= addr < start + count * 2 for start, count in device.streams.values()):
        order = device.order
    else:
        return
    if order == 'little':
        item['fields'] = {k.replace('[15:8]', '[7:0]') if '[15:8]' in k
                          else k.replace('[7:0]', '[15:8]'): v for k,v in item['fields'].items()}


def fifo(device, data, out, notes):
    out['fifo_bytes'] = len(data)
    if not isinstance(device, Lsm6dsv):
        out['fifo_format'] = 'raw'
        return 'FIFO_DATA · %d B' % len(data)
    packets = []
    tag_field = next(f for f in lookup(device.table, 'UI', 0x78)['fields'] if f['name'] == 'TAG_SENSOR')
    for start in range(0, len(data), 7):
        packet = data[start:start+7]
        if len(packet) < 7:
            notes.append('FIFO 尾部不足 7 字节')
            break
        tag = packet[0] >> 3
        item = dict(tag=tag, counter=(packet[0] >> 1) & 3,
                    label=tag_field['values'].get(str(tag), 'Unknown'), raw=hexdata(packet[1:]))
        if tag in (1, 2):
            # FIFO history may predate the active range. Only expose raw axes.
            item['xyz'] = [int.from_bytes(packet[i:i+2], 'little', signed=True) for i in (1,3,5)]
        packets.append(item)
    out['fifo_packets'] = packets
    return 'FIFO · %d 包%s' % (len(packets), (' · ' + packets[0]['label']) if packets else '')


def details(out):
    lines = ['### ' + out['summary'], '', '%s · %s · %s' % (out['sensor'], out['bus'], out['operation'])]
    if 'byte_order' in out:
        lines.append('字节序 %s (%s)' % (out['byte_order'], out['order_source']))
    axes = [s for s in ('accel','gyro') if s+'_scale_source' in out]
    if axes:
        lines += ['', '| 原始值 | X | Y | Z |', '|---|---:|---:|---:|']
        for sensor in axes:
            cells = [str(out.get(sensor+'_'+axis+'_raw', '—')) for axis in 'xyz']
            lines.append('| ' + ' | '.join([sensor] + cells) + ' |')
    if 'registers' in out:
        lines += ['', '| 页与地址 | 寄存器 | 值 | 位域 |', '|---|---|---|---|']
        for reg in out['registers'][:32]:
            desc = []
            for name, field in reg.get('fields', {}).items():
                label = ' ' + field['label'] if 'label' in field else ''
                desc.append('%s=%s%s' % (name, field['value'], label))
            lines.append('| %s 0x%02X | `%s` | `%s` | %s |' % (
                reg['page'], reg['address'], reg['name'], reg['hex'],
                ' · '.join(desc).replace('|', '\\|').replace('\n', ' ')))
    if 'fifo_packets' in out:
        lines += ['', '| TAG | 类型 | 原始值 |', '|---|---|---|']
        for p in out['fifo_packets'][:20]:
            lines.append('| %d | %s | %s |' % (p['tag'], p['label'], p.get('xyz', p['raw'])))
    if 'issues' in out:
        lines.extend(['', '> [!WARNING] ' + ' · '.join(out['issues'])])
    lines.extend(['', '```hex', out['raw'][:384], '```'])
    return '\n'.join(lines)


def decode_transfer(device, bus, address, read, payload, target=None):
    """payload excludes the address/command, includes any transport dummy bytes."""
    out = dict(sensor=device.sensor, bus=bus, operation='READ' if read else 'WRITE',
               register_address=address, raw=hexdata(payload))
    if target is not None:
        out['i2c_address'] = target
    notes = []
    data = bytes(payload)
    if read and isinstance(device, Bmi323):
        skip = 1 if bus == 'SPI' else 2
        out['dummy_bytes'] = skip
        data = data[skip:]
    if address is None or not data:
        return 'fault', dict(out, summary='缺少寄存器地址' if address is None else '有效载荷为空',
                             _severity='warning')

    width = device.width
    addr = address
    regs, words = [], {}
    stream_labels = []
    for i in range(0, len(data), width):
        if read and device.page == device.main and addr == device.fifo:
            if not isinstance(device, Lsm6dsv) or device.increment:
                stream_labels.append(fifo(device, data[i:], out, notes))
                if isinstance(device, Lsm6dsv):
                    addr += (len(data)-i) % 7
                break
        word = data[i:i+width]
        partial = len(word) < width
        value = int.from_bytes(word, 'little')
        if isinstance(device, Icm45608) and addr == 0x7E and device.indirect is not None:
            out['ireg_address'] = device.indirect
        for page, offset in device.locations(addr, read, notes):
            reg = lookup(device.table, page, offset)
            if not reg:
                notes.append('未知寄存器 %s 0x%02X' % (page, offset))
            item = show_register(reg, page, offset, value, len(word), partial)
            fix_byte_labels(device, page, offset, item)
            if page != device.page or offset != addr:
                item['via'] = addr
            if reg and reg['access'] == 'RO' and not read:
                notes.append(reg['name'] + ' 为只读寄存器')
            if read and page in (device.main, 'SPI2') and addr == device.table['who_am_i']['reg']:
                out['id'] = value & 0xFF
                out['id_match'] = any(out['id'] == v['value'] for v in device.table['who_am_i']['values'])
                if not out['id_match']:
                    notes.append('芯片 ID 不匹配')
            regs.append(item)
        if partial:
            if not (read and addr == 0):
                notes.append('仅收到 16 位寄存器的低字节')
            break
        if read and device.page in (device.main, 'SPI2'):
            words[addr] = word
        device.observe(addr, value, read, notes)
        addr = device.advance(addr)

    if bus in ('I2C','I3C'):
        # Bosch resets the next read to the last explicitly written subaddress.
        device.pointer = address if isinstance(device, Bmi323) else addr
    if words:
        stream_labels.extend(device.samples(words, out, notes))
        if isinstance(device, (Icm42688p, Icm45608)) and device.page == device.main:
            a = device.fifo - 2
            if a in words and a + 1 in words:
                out['fifo_count'] = int.from_bytes(words[a] + words[a+1], device.count_order)
    if regs:
        out['registers'] = regs
        first = regs[0]
        out.update(page=first['page'], register=first['name'], value=first['value'])
        if first.get('fields'):
            out['fields'] = first['fields']
        label = first['name'] + '=' + first['hex']
        if 'id' in out and first['address'] == device.table['who_am_i']['reg']:
            label = first['name'] + '=0x%02X' % out['id']
        if len(regs) > 1:
            label += ' +%d' % (len(regs)-1)
        elif len(regs) == 1 and not stream_labels:
            for key, field in first.get('fields', {}).items():
                if 'label' in field and (key.startswith('FS_') or key.endswith('_FS_SEL')
                                        or 'range' in key or 'odr' in key.lower()):
                    label += ' · ' + field['label'].split(',')[0].split(' (')[0]
    else:
        label = 'FIFO_DATA'
        out['register'] = 'FIFO_DATA_OUT_TAG' if isinstance(device, Lsm6dsv) else 'FIFO_DATA'
    prefix = ('R' if read else 'W') + ' 0x%02X ' % address
    out['summary'] = prefix + (' · '.join(stream_labels) if stream_labels else label)
    if 'id_match' in out:
        out['summary'] += ' ✓' if out['id_match'] else ' ID 不符'
    if notes:
        out.update(issues=list(dict.fromkeys(notes)), _severity='warning')
    else:
        out['_severity'] = 'success' if out.get('id_match') else 'info'
    out['_markdown'] = details(out)
    kind = 'fifo' if 'fifo_bytes' in out else 'sample' if stream_labels else 'register'
    return kind, out
