import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';
import 'dialogs.dart';
import 'settings_page.dart';
import 'vault.dart';

/// Asks the person for one file and answers where it is; null when they chose none.
Future<String?> _chooseFile(BuildContext context) async =>
    switch (await pickFiles(context, multiple: false)) {
      PickedFiles(:final files) => files.first.path,
      _ => null,
    };

typedef _Held = ({Config config, List<ProviderRow> providers});

/// The settings page about where vaults can be: the types on offer, and the libraries that add more.
class ProvidersPage extends StatefulWidget {
  const ProvidersPage({
    super.key,
    required this.vault,
    this.choose = _chooseFile,
  });

  final Vault vault;

  /// How the person points at a library.
  final Future<String?> Function(BuildContext context) choose;

  @override
  State<ProvidersPage> createState() => _ProvidersPageState();
}

class _ProvidersPageState extends LoadedPageState<ProvidersPage, _Held> {
  Core get _core => widget.vault.core;

  @override
  Future<_Held> read() async =>
      (config: await _core.config(), providers: await _core.providers());

  Future<void> _add(_Held held) async {
    final path = await widget.choose(context);
    if (path == null || !mounted) return;
    final sure = await showVaultDialog<bool>(
      context,
      widget.vault,
      builder: (context) => ShellDialog(
        title: 'Add this library?',
        body: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 12,
          children: [
            SelectableText(path, style: monospace(context)),
            Text(
              'It runs inside Guácara. It can see every secret you open and every password you type here, and do '
              'anything you can do on this computer. Add it only if you trust who made it.',
              style: TextStyle(color: LookTokens.of(context).danger),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Add it'),
          ),
        ],
      ),
    );
    if (sure != true || !mounted) return;
    final before = {for (final row in held.providers) row.id};
    if (!await change(() => _core.addLibrary(path)) || !mounted) return;
    // A vault whose type was missing can be opened now.
    await widget.vault.refresh();
    final now = await _core.providers();
    if (!mounted) return;
    final names = [
      for (final row in now)
        if (!before.contains(row.id)) row.name,
    ];
    ShellNotices.maybeOf(context)?.show(
      names.isEmpty
          ? 'The library is added'
          : 'New vaults can be of the type ${names.join(', ')}',
    );
  }

  @override
  Widget page(BuildContext context, _Held held) {
    final (:config, :providers) = held;
    final failed = config.failed;
    final libraries = config.libraries;
    return SettingsList(
      children: [
        SettingsGroup(
          title: 'Types of vault',
          children: [
            for (final row in providers.where(
              (row) => row.demonstration != true,
            ))
              SettingsRow(
                title: row.name,
                description: row.available == true
                    ? null
                    : row.why ?? 'It does not work on this computer',
              ),
          ],
        ),
        SettingsGroup(
          title: 'Libraries that add more',
          description:
              'A provider library lets Guácara open another kind of vault. Its settings, its unlocking and its items '
              'appear here as those of any other.',
          children: [
            for (final path in libraries)
              SettingsRow(
                key: ValueKey('library $path'),
                title: plainFileName(path),
                content: SelectableText(path, style: monospace(context)),
                control: TextButton(
                  onPressed: () => change(() => _core.removeLibrary(path)),
                  child: Text(
                    'Remove',
                    semanticsLabel: 'Remove ${plainFileName(path)}',
                  ),
                ),
              ),
            for (final why in failed)
              SettingsRow(
                title: 'A library did not load',
                content: SelectableText(
                  why,
                  style: TextStyle(color: LookTokens.of(context).danger),
                ),
              ),
            SettingsRow(
              title: libraries.isEmpty ? 'None is added' : 'Another library',
              description:
                  'One that is removed is used until Guácara is started again.',
              control: TextButton(
                onPressed: () => _add(held),
                child: const Text('Add a library'),
              ),
            ),
          ],
        ),
      ],
    );
  }
}

/// The last part of a path, of either kind of separator.
String plainFileName(String path) => path
    .split(RegExp(r'[/\\]'))
    .lastWhere((part) => part.isNotEmpty, orElse: () => path);
