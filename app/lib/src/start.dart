import 'dart:io';

import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import '../look.dart';

/// Among the arguments of a start: opens the quick search of the app that runs. For a desktop that gives an app no keys
/// of its own in every program, and lets the person bind some to a command.
const quickWord = '--search';

/// The file after `--config`, or in `--config=<file>`.
String? configFrom(List<String> arguments) {
  for (final (index, argument) in arguments.indexed) {
    if (argument.startsWith('--config=')) {
      return argument.substring('--config='.length);
    }
    if (argument == '--config' && index + 1 < arguments.length) {
      return arguments[index + 1];
    }
  }
  return null;
}

/// The configuration [config] as one place, however it was written: one Guácara runs for each.
String? placeOf(String? config) {
  if (config == null) return null;
  final file = File(config).absolute;
  try {
    return file.resolveSymbolicLinksSync();
  } on FileSystemException {
    return file.path;
  }
}

/// Why this start of the app opens nothing: another one has the vaults, and does not take over from it.
class CannotStart extends StatelessWidget {
  const CannotStart(this.why, {super.key});

  final OneAppTrouble why;

  @override
  Widget build(BuildContext context) => MaterialApp(
    title: 'Guácara',
    theme: guacaraLook.theme(Brightness.light),
    darkTheme: guacaraLook.theme(Brightness.dark),
    home: Scaffold(
      body: EmptyState(
        icon: Icons.error_outline,
        title: 'Guácara runs already',
        body: switch (why) {
          OneAppTrouble.otherRights =>
            'The one that runs has other rights on this computer, or is of another person. Quit it, then open Guácara '
                'again.',
          OneAppTrouble.otherVersion => 'The one that runs is of another version. Quit it, then open Guácara again.',
          _ => 'The one that runs does not answer. Quit it, then open Guácara again.',
        },
        problem: true,
        actions: const [FilledButton(onPressed: quitApp, child: Text('Close'))],
      ),
    ),
  );
}
