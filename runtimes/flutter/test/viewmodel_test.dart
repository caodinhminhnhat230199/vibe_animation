import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/src/bridge/native_instance.dart';

final Object _skip =
    Platform.environment['VBIE_FFI_LIB'] == null ? 'VBIE_FFI_LIB not set' : false;

void main() {
  test('ViewModel FFI round trips across number, bool, string, color, trigger', () {
    final json = jsonEncode({
      'format': 'vbie',
      'version': {'major': 1, 'minor': 8},
      'minRuntime': {'major': 1, 'minor': 8},
      'objects': [
        {'type': 'ViewModel', 'id': 10, 'name': 'VM'},
        {
          'type': 'ViewModelProperty',
          'id': 11,
          'parentId': 10,
          'name': 'count',
          'vmKind': 'number',
          'numberValue': 2,
        },
        {
          'type': 'ViewModelProperty',
          'id': 12,
          'parentId': 10,
          'name': 'on',
          'vmKind': 'boolean',
          'boolDefault': true,
        },
        {
          'type': 'ViewModelProperty',
          'id': 13,
          'parentId': 10,
          'name': 'label',
          'vmKind': 'string',
          'stringValue': 'OK',
        },
        {
          'type': 'ViewModelProperty',
          'id': 14,
          'parentId': 10,
          'name': 'tint',
          'vmKind': 'color',
          'colorDefault': '#FF102030',
        },
        {
          'type': 'ViewModelProperty',
          'id': 15,
          'parentId': 10,
          'name': 'ping',
          'vmKind': 'trigger',
        },
        {'type': 'Artboard', 'id': 1, 'name': 'Main', 'width': 100, 'height': 100, 'viewModelId': 10},
      ],
    });
    final inst = NativeInstance.load(Uint8List.fromList(utf8.encode(json)));
    addTearDown(inst.dispose);

    final props = inst.vmProperties();
    expect(props, hasLength(5));
    expect(props[2].kind, VbieVmKind.string);
    expect(props[2].value, 'OK');

    expect(inst.vmSetNumber('count', 9), isTrue);
    expect(inst.vmGetNumber('count'), 9.0);
    expect(inst.vmSetBool('on', false), isTrue);
    expect(inst.vmGetBool('on'), isFalse);
    expect(inst.vmSetString('label', 'PRO'), isTrue);
    expect(inst.vmGetString('label'), 'PRO');
    expect(inst.vmSetColor('tint', 0xFFAA00BB), isTrue);
    expect(inst.vmGetColor('tint'), 0xFFAA00BB);
    expect(inst.vmFireTrigger('ping'), isTrue);
  }, skip: _skip);
}
