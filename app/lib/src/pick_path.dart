import 'package:caney/caney.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'dialogs.dart';
import 'vault.dart';

Future<String?> _chooseFile(BuildContext context) async =>
    switch (await pickFiles(context, multiple: false)) {
      PickedFiles(:final files) => files.first.path,
      _ => null,
    };

Future<String?> _chooseFolder(BuildContext context) async =>
    switch (await pickFolder(context)) {
      PickedFolder(:final path) => path,
      _ => null,
    };

Future<String?> _chooseNewFile(BuildContext context) async =>
    switch (await pickNewFile(context)) {
      PickedNewFile(:final path) => path,
      _ => null,
    };

/// How the person points at a place on this computer; each answers null when they chose none.
typedef Choosers = ({
  Future<String?> Function(BuildContext context) file,
  Future<String?> Function(BuildContext context) folder,
  Future<String?> Function(BuildContext context) newFile,
});

const _system = (
  file: _chooseFile,
  folder: _chooseFolder,
  newFile: _chooseNewFile,
);

/// Asks for the path a setting of [kind] holds; null when the person chose none.
///
/// A file that may have to be made may be there as well, and the system's dialog for a new one offers to replace what is there: so
/// the person says which first.
Future<String?> pickPath(
  BuildContext context,
  Vault vault,
  PathKind kind, {
  Choosers choosers = _system,
}) async {
  switch (kind) {
    case PathKind.file:
      return choosers.file(context);
    case PathKind.folder:
      return choosers.folder(context);
    case PathKind.newFile:
      final isThere = await showVaultDialog<bool>(
        context,
        vault,
        builder: (context) => ShellDialog(
          title: 'Is the file there already?',
          body: const Text(
            'Choose the file, or the place where a new one will be made. Nothing is written yet.',
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(context).pop(),
              child: const Text('Cancel'),
            ),
            TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: const Text('A new file'),
            ),
            FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: const Text('It is there'),
            ),
          ],
        ),
      );
      if (isThere == null || !context.mounted) return null;
      return isThere ? choosers.file(context) : choosers.newFile(context);
  }
}
