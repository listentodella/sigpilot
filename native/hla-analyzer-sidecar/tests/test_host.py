import json
import os
from pathlib import Path
import subprocess
import sys
import unittest
from fractions import Fraction

sys.dont_write_bytecode = True
HOST = Path(__file__).resolve().parents[1]
ROOT = HOST.parents[1]
sys.path.insert(0, str(HOST))
from saleae.data import GraphTime, GraphTimeDelta
from saleae.analyzers import HighLevelAnalyzer, StringSetting, NumberSetting, ChoicesSetting, configured_instance, settings_for
from main import decode_value, encode_value, validate_template, render, AnalyzerFrame

MANIFEST = ROOT / 'testdata/hla/original/extension.json'


def initial(cls='Counter', op='start', settings=None, **kwargs):
    return dict(op=op, manifest_path=str(MANIFEST), entry_point='fixture.' + cls,
                settings={} if settings is None else settings, sample_rate_hz=1000000, **kwargs)


def frame(kind='x', start=0, end=1, data=None):
    return dict(type=kind, start_sample=start, end_sample=end, data={} if data is None else data)


def run(requests, raw=None):
    wire = raw if raw is not None else ''.join(json.dumps(r) + '\n' for r in requests)
    result = subprocess.run([sys.executable, '-I', str(HOST / 'main.py')], input=wire,
                            capture_output=True, text=True, timeout=15,
                            env=dict(os.environ, PYTHONPATH='/does/not/exist'))
    return result.returncode, [json.loads(line) for line in result.stdout.splitlines()], result.stderr


class ProtocolTests(unittest.TestCase):
    def success(self, requests):
        code, responses, stderr = run(requests + [{'op': 'finish'}])
        self.assertEqual(code, 0, responses)
        self.assertEqual(responses[-1], {'done': True})
        return responses, stderr

    def test_inspect_inherited_schema_no_init(self):
        responses, stderr = self.success([initial(op='inspect')])
        schema = {s['id']: s for s in responses[0]['settings']}
        self.assertEqual(schema['label'], {'id': 'label', 'kind': 'string', 'default': 'child'})
        self.assertEqual(schema['step'], {'id': 'step', 'kind': 'number', 'default': 2, 'min': 1, 'max': 10})
        self.assertEqual(schema['mode']['choices'], ['one', 'two'])
        self.assertIn('count', responses[0]['result_types'])
        self.assertNotIn('initialized', stderr)

    def test_state_override_before_init_and_print_hygiene(self):
        requests = [initial(settings={'step': 3, 'label': 'override', 'mode': 'two'}),
                    {'op': 'batch', 'frames': [frame()]}, {'op': 'batch', 'frames': [frame(start=1, end=2)]}]
        responses, stderr = self.success(requests)
        self.assertEqual(responses[0], {'ready': True})
        self.assertEqual(responses[1]['frames'][0]['text'], 'count local:override 3')
        self.assertEqual(responses[2]['frames'][0]['data']['count'], {'Signed': 6})
        self.assertIn('fixture imported', stderr)
        self.assertIn('fixture initialized', stderr)
        self.assertEqual(stderr.count('fixture decoded'), 2)
        again, _ = self.success(requests)
        self.assertEqual(responses, again)

    def test_defaults(self):
        responses, _ = self.success([initial(), {'op': 'batch', 'frames': [frame()]}])
        self.assertEqual(responses[1]['frames'][0]['text'], 'count local:child 2')

    def test_batching_equivalence(self):
        frames = [frame(start=i, end=i+1) for i in range(17)]
        whole, _ = self.success([initial(), {'op': 'batch', 'frames': frames}])
        split, _ = self.success([initial()] + [{'op': 'batch', 'frames': frames[i:i+3]} for i in range(0, 17, 3)])
        self.assertEqual(whole[1]['frames'], [f for r in split[1:-1] for f in r['frames']])

    def test_variants_and_fallback(self):
        responses, _ = self.success([initial('Variants'), {'op': 'batch', 'frames':
                                    [frame('none'), frame('single'), frame('list'), frame('empty')]}])
        output = responses[1]['frames']
        self.assertEqual([f['text'] for f in output], ['single', 'list', 'list'])

    def test_nested_tagged_roundtrip(self):
        data = {'nested': {'Map': {'values': {'List': [
            {'Text': 'é\n'}, {'Signed': -2**63}, {'Signed': 7}, {'Unsigned': 7},
            {'Unsigned': 2**64-1}, {'Float': 1.25}, {'Boolean': True},
            {'Bytes': [0, 255]}, {'Null': None}]}}}}
        responses, _ = self.success([initial('Echo'), {'op': 'batch', 'frames': [frame(data=data)]}])
        self.assertEqual(responses[1]['frames'][0]['data'], data)

    def test_long_origin_precision(self):
        start = 2**64 - 2
        origin = {'numerator': 2**63-1, 'denominator': 7}
        responses, _ = self.success([initial('Echo', time_origin=origin),
                                    {'op': 'batch', 'frames': [frame(start=start, end=start+1)]}])
        self.assertEqual(responses[1]['frames'][0]['start_sample'], start)
        self.assertEqual(responses[1]['frames'][0]['end_sample'], start+1)

    def test_invalid_settings(self):
        for settings in ({'unknown': 1}, {'label': 1}, {'mode': 'bad'}, {'step': 0},
                         {'step': 11}, {'step': True}, {'step': float('nan')}, {'step': float('inf')}):
            for op in ('start', 'inspect'):
                with self.subTest(settings=settings, op=op):
                    code, responses, _ = run([initial(op=op, settings=settings)])
                    self.assertNotEqual(code, 0)
                    self.assertIn('error', responses[0])

    def test_manifest_checked_before_import(self):
        for cls in ('NotHLA', 'Missing'):
            code, responses, stderr = run([initial(cls, op='inspect')])
            self.assertNotEqual(code, 0)
            self.assertIn('manifest feature', responses[0]['error'])
            self.assertNotIn('fixture imported', stderr)

    def test_template_rejected_inspect_and_start(self):
        for op in ('inspect', 'start'):
            code, responses, _ = run([initial('BadTemplate', op=op)])
            self.assertNotEqual(code, 0)
            self.assertIn('template', responses[0]['error'])

    def test_plugin_errors(self):
        for cls, error in [('OffGrid', 'off the sample grid'), ('Negative', 'output sample'),
                           ('BadReturn', 'decode must return'), ('Raises', 'fixture decode error')]:
            with self.subTest(cls=cls):
                code, responses, _ = run([initial(cls), {'op': 'batch', 'frames': [frame()]}])
                self.assertNotEqual(code, 0)
                self.assertEqual(responses[0], {'ready': True})
                self.assertIn(error, responses[1]['error'])

    def test_input_errors(self):
        for raw in (frame(start=-1), frame(end=2**64), frame(start=True), frame(start=2, end=1),
                    frame(data={'x': {'Bytes': [256]}}), frame(data={'x': {'Unsigned': -1}}),
                    frame(data={'x': {'Signed': 2**63}}), frame(data={'x': {'Float': float('inf')}}),
                    frame(data={'x': {'Null': False}}), frame(data={'x': {'Unknown': 1}})):
            code, responses, _ = run([initial('Echo'), {'op': 'batch', 'frames': [raw]}])
            self.assertNotEqual(code, 0)
            self.assertIn('error', responses[-1])
        for field, value in [('sample_rate_hz', 0), ('sample_rate_hz', 2**64),
                             ('time_origin', {'numerator': 0, 'denominator': 0})]:
            first = initial()
            first[field] = value
            code, responses, _ = run([first])
            self.assertNotEqual(code, 0)
            self.assertIn('error', responses[-1])
        code, responses, _ = run([], raw='not json\n')
        self.assertNotEqual(code, 0)
        self.assertIn('error', responses[0])
        code, responses, _ = run([initial('Echo')])
        self.assertNotEqual(code, 0)
        self.assertIn('EOF', responses[-1]['error'])

    def test_inspect_batch_invalid_and_unknown_operation(self):
        for first, next_request in [(initial(op='inspect'), {'op': 'batch', 'frames': []}),
                                    (initial(), {'op': 'unknown'})]:
            code, responses, _ = run([first, next_request])
            self.assertNotEqual(code, 0)
            self.assertIn('error', responses[-1])


    def test_legacy_new_receives_settings_mapping(self):
        responses, _ = self.success([initial('Legacy', settings={'label': 'x'}),
                                     {'op': 'batch', 'frames': [frame()]}])
        output = responses[-2]['frames'][0]
        self.assertEqual(output['data']['label'], {'Text': 'x!'})
        self.assertEqual(output['text'], 'legacy')
        defaults, _ = self.success([initial('Legacy'), {'op': 'batch', 'frames': [frame()]}])
        self.assertEqual(defaults[-2]['frames'][0]['data']['label'], {'Text': 'base!'})


class ShimTests(unittest.TestCase):
    def test_time_arithmetic(self):
        t = GraphTime(Fraction(2**63-1, 7))
        delta = GraphTimeDelta(0, 1)
        self.assertEqual((t + delta) - t, delta)
        self.assertEqual((t + delta) - delta, t)
        self.assertEqual(delta + t, t + delta)
        self.assertGreater(t + delta, t)
        self.assertTrue(t <= t)
        self.assertEqual(delta * 2 / 2, delta)
        self.assertEqual(delta / delta, 1)
        self.assertEqual(-(-delta), delta)
        self.assertEqual(abs(-delta), delta)
        self.assertEqual(GraphTimeDelta(milliseconds=1, nanoseconds=1).fraction, Fraction(1000001, 10**9))
        self.assertEqual(GraphTime(0.1).fraction, Fraction(1, 10))
        self.assertEqual(float(GraphTime('0.125')), 0.125)
        self.assertEqual(float(str(GraphTimeDelta('0.125'))), 0.125)
        with self.assertRaises(ValueError):
            GraphTime(float('nan'))

    def test_public_time_constructor_and_utc(self):
        from datetime import datetime, timezone, timedelta
        utc = datetime(2026, 1, 2, 3, 4, 5, tzinfo=timezone.utc)
        t = GraphTime(utc, 2, microsecond=3, nanosecond=4, picosecond=5)
        self.assertEqual(str(t), '2026-01-02T03:04:05.002003004005Z')
        self.assertEqual(t.as_datetime(), utc + timedelta(milliseconds=2, microseconds=3))
        delta = GraphTimeDelta(second=1, millisecond=2, microsecond=3, nanosecond=4, picosecond=5)
        self.assertEqual(delta.fraction, Fraction(1002003004005, 10**12))
        self.assertEqual(GraphTime(utc.astimezone(timezone(timedelta(hours=8)))), GraphTime(utc))
        self.assertEqual(GraphTimeDelta(0, 1).fraction, Fraction(1, 1000))

    def test_number_defaults_are_inside_declared_bounds(self):
        self.assertEqual(NumberSetting(min_value=1).schema('x')['default'], 1)
        self.assertEqual(NumberSetting(max_value=-1).schema('x')['default'], -1)
        self.assertEqual(NumberSetting(min_value=-1, max_value=1).schema('x')['default'], 0)
        with self.assertRaises(ValueError):
            NumberSetting(min_value=1, default=0).schema('x')

    def test_templates(self):
        for text in ('{{helper data.x}}', '{{#each data.x}}{{/each}}', '{{{data.x}}}', '{{unknown}}', '{{data.x', '{{!comment}}'):
            with self.subTest(text=text), self.assertRaises(ValueError):
                validate_template(text)
        validate_template('{{ type }} {{data.nested.x}}')
        f = AnalyzerFrame('x', GraphTime(), GraphTime(), {'nested': {'x': True}})
        self.assertEqual(render(f, {'x': '{{ type }} {{data.nested.x}}'}), 'x true')
        self.assertEqual(render(f, {'x': ''}), '')
        with self.assertRaises(ValueError):
            render(f, {'x': '{{data.missing}}'})

    def test_setting_shadow_and_instance_isolation(self):
        class Base(HighLevelAnalyzer):
            a = StringSetting(default='a')
            b = NumberSetting(default=2)
        class Child(Base):
            b = 'not a setting'
            def __init__(self):
                self.seen = self.a
        self.assertEqual(list(settings_for(Child)), ['a'])
        first = configured_instance(Child, {'a': 'custom'})
        second = configured_instance(Child, {})
        self.assertEqual(first.seen, 'custom')
        self.assertEqual(second.seen, 'a')
        self.assertEqual(Child.a.default, 'a')

    def test_output_validation_and_descriptor_bounds(self):
        for value in (2**64, -(2**63)-1, float('nan'), float('inf'), {1: 'x'}, object()):
            with self.subTest(value=value), self.assertRaises(ValueError):
                encode_value(value)
        for kwargs in ({'min_value': float('inf')}, {'min_value': 2, 'max_value': 1}):
            with self.assertRaises(ValueError):
                NumberSetting(**kwargs)
        with self.assertRaises(ValueError):
            ChoicesSetting([])
        for value in ({}, {'Text': 1}, {'Boolean': 1}, {'Signed': True}):
            with self.assertRaises(ValueError):
                decode_value(value)

    def test_output_sample_limits(self):
        from main import Session
        session = Session.__new__(Session)
        session.origin, session.rate = Fraction(0), 1
        self.assertEqual(session.sample(GraphTime(2**64-1)), 2**64-1)
        for time in (GraphTime(-1), GraphTime(2**64), GraphTime(Fraction(1, 3)), 0.0):
            with self.subTest(time=time), self.assertRaises(ValueError):
                session.sample(time)



    def test_legacy_new_convention_and_validation(self):
        class Legacy(HighLevelAnalyzer):
            label = StringSetting(default='base')

            def __new__(cls, settings, *args, **kwargs):
                compatible = dict(settings)
                compatible['label'] = compatible.get('label', '') + '!'
                return super().__new__(cls, compatible, *args, **kwargs)

            def __init__(self):
                self.seen = self.label

        self.assertEqual(configured_instance(Legacy, {'label': 'x'}).seen, 'x!')
        self.assertEqual(configured_instance(Legacy, {}).seen, 'base!')
        with self.assertRaises(ValueError):
            configured_instance(Legacy, {'label': 1})
        with self.assertRaises(ValueError):
            configured_instance(Legacy, {'unknown': 1})

    def test_rich_markdown_and_severity_contract(self):
        from main import render_detail_markdown, resolve_severity, rich_specs_for

        result_types = {
            'cfg': {
                'format': 'Config {{data.reg}}={{data.val}}',
                'detail_markdown': '### Config `{{data.reg}}`\nValue: **{{data.val}}**',
                'severity': 'Info',
            },
            'plain': {
                'format': 'Plain {{data.x}}',
            },
        }
        md_templates, severities = rich_specs_for(result_types)
        t0, t1 = GraphTime(0), GraphTime(1)

        cfg = AnalyzerFrame('cfg', t0, t1, {'reg': 'CTRL1', 'val': '0x25'})
        self.assertEqual(render_detail_markdown(cfg, md_templates), '### Config `CTRL1`\nValue: **0x25**')
        self.assertEqual(resolve_severity(cfg, severities), 'info')

        override = AnalyzerFrame('cfg', t0, t1, {
            'reg': 'CTRL1',
            'val': '0xFF',
            '_markdown': '> [!ERROR] CRC mismatch on `CTRL1`',
            '_severity': 'ERROR',
        })
        self.assertEqual(render_detail_markdown(override, md_templates), '> [!ERROR] CRC mismatch on `CTRL1`')
        self.assertEqual(resolve_severity(override, severities), 'error')

        plain = AnalyzerFrame('plain', t0, t1, {'x': 1})
        self.assertIsNone(render_detail_markdown(plain, md_templates))
        self.assertIsNone(resolve_severity(plain, severities))

        with self.assertRaises(ValueError):
            rich_specs_for({'bad': {'severity': 'critical'}})
        with self.assertRaises(ValueError):
            rich_specs_for({'bad': {'detail_markdown': '{{{raw}}}'}})

    def test_rich_markdown_showcase_sample_end_to_end(self):
        showcase_manifest = ROOT / 'examples/hla/rich-markdown-showcase/extension.json'
        self.assertTrue(showcase_manifest.is_file(), f'missing {showcase_manifest}')

        entry = 'HighLevelAnalyzer.RichMarkdownShowcaseHla'
        inspect_req = dict(
            op='inspect',
            manifest_path=str(showcase_manifest),
            entry_point=entry,
            settings={},
            sample_rate_hz=1_000_000,
        )
        code, inspect_res, _ = run([inspect_req, {'op': 'finish'}])
        self.assertEqual(code, 0, inspect_res)
        schema = {s['id']: s for s in inspect_res[0]['settings']}
        self.assertEqual(schema['device_label']['kind'], 'string')
        self.assertEqual(schema['warn_payload_bytes']['kind'], 'number')
        self.assertEqual(schema['presentation_mode']['choices'], ['Full Showcase', 'Compact Summary'])

        start_req = dict(
            op='start',
            manifest_path=str(showcase_manifest),
            entry_point=entry,
            settings={'device_label': 'Sensor Bus', 'warn_payload_bytes': 4, 'presentation_mode': 'Full Showcase'},
            sample_rate_hz=1_000_000,
        )
        # 4 I2C transactions triggering info, success, warning (4B burst), and error (NACK)
        i2c_frames = [
            # Tx 1 -> bus_info (static template + NOTE callout)
            frame('start', 10, 12),
            frame('address', 12, 20, {'address': encode_value(bytes([0x6A])), 'read': encode_value(False), 'ack': encode_value(True)}),
            frame('data', 20, 30, {'data': encode_value(bytes([0x12])), 'ack': encode_value(True)}),
            frame('stop', 30, 32),
            # Tx 2 -> bus_ok (static template + GFM table + TIP callout)
            frame('start', 40, 42),
            frame('address', 42, 50, {'address': encode_value(bytes([0x6A])), 'read': encode_value(True), 'ack': encode_value(True)}),
            frame('data', 50, 60, {'data': encode_value(bytes([0x05])), 'ack': encode_value(True)}),
            frame('stop', 60, 62),
            # Tx 3 -> bus_warn (4B burst -> dynamic GFM byte table + WARNING callout + hex dump)
            frame('start', 70, 72),
            frame('address', 72, 80, {'address': encode_value(bytes([0x6A])), 'read': encode_value(True), 'ack': encode_value(True)}),
            frame('data', 80, 90, {'data': encode_value(bytes([0x01])), 'ack': encode_value(True)}),
            frame('data', 90, 100, {'data': encode_value(bytes([0x02])), 'ack': encode_value(True)}),
            frame('data', 100, 110, {'data': encode_value(bytes([0x03])), 'ack': encode_value(True)}),
            frame('data', 110, 120, {'data': encode_value(bytes([0x04])), 'ack': encode_value(True)}),
            frame('stop', 120, 122),
            # Tx 4 -> bus_error (NACK -> dynamic ERROR callout + hex dump + escaped HTML check)
            frame('start', 130, 132),
            frame('address', 132, 140, {'address': encode_value(bytes([0x6B])), 'read': encode_value(False), 'ack': encode_value(False)}),
            frame('stop', 140, 142),
        ]
        code, responses, _ = run([start_req, {'op': 'batch', 'frames': i2c_frames}, {'op': 'finish'}])
        self.assertEqual(code, 0, responses)
        out = responses[1]['frames']
        self.assertEqual([f['type'] for f in out], ['bus_info', 'bus_ok', 'bus_warn', 'bus_error'])
        self.assertEqual([f.get('severity') for f in out], ['info', 'success', 'warning', 'error'])
        self.assertIn('> [!NOTE]', out[0]['detail_markdown'])
        self.assertIn('| :--- | :---: | ---: |', out[1]['detail_markdown'])
        self.assertIn('> [!TIP]', out[1]['detail_markdown'])
        self.assertIn('> [!WARNING]', out[2]['detail_markdown'])
        self.assertIn('```hex', out[2]['detail_markdown'])
        self.assertIn('> [!ERROR]', out[3]['detail_markdown'])
        self.assertIn("<script>alert('blocked')</script>", out[3]['detail_markdown'])

    def test_sigpilot_native_sdk_namespace_and_helpers(self):
        from sigpilot import analyzers as sp_analyzers
        from sigpilot import data as sp_data

        self.assertIs(sp_analyzers.HighLevelAnalyzer, HighLevelAnalyzer)
        self.assertIs(sp_analyzers.AnalyzerFrame, AnalyzerFrame)
        self.assertIs(sp_analyzers.StringSetting, StringSetting)
        self.assertIs(sp_analyzers.NumberSetting, NumberSetting)
        self.assertIs(sp_analyzers.ChoicesSetting, ChoicesSetting)
        self.assertIs(sp_data.GraphTime, GraphTime)
        self.assertIs(sp_data.GraphTimeDelta, GraphTimeDelta)

        self.assertEqual(
            (sp_analyzers.Severity.INFO, sp_analyzers.Severity.SUCCESS,
             sp_analyzers.Severity.WARNING, sp_analyzers.Severity.ERROR),
            ('info', 'success', 'warning', 'error'),
        )
        self.assertEqual(
            sp_analyzers.callout('warning', 'Line 1\nLine 2'),
            '> [!WARNING] Line 1\n> Line 2',
        )
        with self.assertRaises(ValueError):
            sp_analyzers.callout('unknown', 'bad')

        table = sp_analyzers.markdown_table(
            ['Col', 'Val'],
            [['a|b', 42]],
            alignments=['left', 'right'],
        )
        self.assertEqual(
            table,
            '| Col | Val |\n| :--- | ---: |\n| a\\|b | 42 |',
        )
        self.assertEqual(sp_analyzers.code_block('01 02', 'hex'), '```hex\n01 02\n```')
        self.assertIn('0000: 41 42', sp_analyzers.hex_dump(b'AB'))
        self.assertIn('|AB|', sp_analyzers.hex_dump(b'AB'))

if __name__ == '__main__':
    unittest.main()
