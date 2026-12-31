// Writes lib/src/core/*.g.dart from the documents the library's app kind describes itself with
// (crates/guacara-app/describes). `dart run tool/generate.dart`, from the app's folder; with --check it writes nothing
// and fails when one is stale.
import 'dart:io';

const _from = '../crates/guacara-app/describes';
const _to = 'lib/src/core';

const _types = [
  ('app_settings', 'AppSettings'),
  ('config', 'Config'),
  ('providers', 'Providers'),
  ('instances', 'Instances'),
  ('instance_row', 'InstanceRow'),
  ('unlocking', 'Unlocking'),
  ('unlocked', 'Unlocked'),
  ('listing', 'Listing'),
  ('items', 'Items'),
  ('item', 'Item'),
  ('places', 'Places'),
  ('looked', 'Looked'),
  ('revealed', 'Revealed'),
  ('writing', 'Writing'),
  ('removing', 'Removing'),
  ('written', 'Written'),
  ('acting', 'Acting'),
  ('acted', 'Acted'),
  ('generating', 'Generating'),
  ('generated', 'Generated'),
  ('instance_form', 'InstanceForm'),
  ('saving_instance', 'SavingInstance'),
  ('saved', 'Saved'),
  ('routes', 'Routes'),
  ('saving_route', 'SavingRoute'),
  ('web', 'Web'),
  ('key_made', 'KeyMade'),
  ('browsers', 'Browsers'),
  ('browser_setup', 'BrowserSetup'),
  ('sharing', 'Sharing'),
  ('ssh_keys', 'SshKeys'),
  ('machines', 'Machines'),
  ('nearby', 'Nearby'),
  ('machine', 'Machine'),
  ('serving', 'Serving'),
  ('ways', 'Ways'),
  ('program', 'Program'),
  ('programs', 'Programs'),
  ('pairing_request', 'PairingRequest'),
  ('pairing', 'Pairing'),
  ('agents', 'Agents'),
];

Future<void> main(List<String> arguments) async {
  final check = [if (arguments.contains('--check')) '--check'];
  final runs = [
    ['$_from/guacara_app.kinds.json', '-o', '$_to/kinds.g.dart'],
    for (final (name, type) in _types)
      [
        'types',
        '$_from/$name.schema.json',
        '-o',
        '$_to/$name.g.dart',
        '--name',
        type,
      ],
  ];
  for (final run in runs) {
    final done = await Process.run(Platform.resolvedExecutable, [
      'run',
      'guatiao:kind',
      ...run,
      ...check,
    ]);
    stdout.write(done.stdout);
    stderr.write(done.stderr);
    if (done.exitCode != 0) exit(done.exitCode);
  }
}
