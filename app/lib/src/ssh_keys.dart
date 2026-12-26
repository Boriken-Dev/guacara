import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';
import 'grants.dart';
import 'settings_page.dart';
import 'sharing.dart';
import 'vault.dart';

/// The settings page of the SSH agent: whether it runs, and which keys it offers.
class SshKeysPage extends StatefulWidget {
  const SshKeysPage({super.key, required this.vault, required this.sharing});

  final Vault vault;
  final SharingLink sharing;

  @override
  State<SshKeysPage> createState() => _SshKeysPageState();
}

class _SshKeysPageState
    extends LoadedPageState<SshKeysPage, List<SshKeysKeysItem>> {
  Core get _core => widget.vault.core;

  @override
  Future<List<SshKeysKeysItem>> read() => _core.sshKeys();

  Future<void> _serve(bool on) async {
    await keep(context, () => _core.serveKeys(on));
    await widget.sharing.refresh();
  }

  Future<void> _add(List<SshKeysKeysItem> held) async {
    final grant = await pickGrant(
      context,
      widget.vault,
      title: 'Offer a key',
      where: (item) => item.kind == 'key',
      nothing: 'It holds no item of the kind Key.',
      without: const {remoteProvider},
    );
    if (grant == null || !mounted || held.any((key) => _of(key) == grant)) {
      return;
    }
    await change(
      () => _core.saveSshKeys([
        ...held,
        SshKeysKeysItem(vault: grant.vault, item: grant.item, ask: true),
      ]),
    );
  }

  static Grant _of(SshKeysKeysItem key) => (vault: key.vault, item: key.item);

  @override
  Widget page(BuildContext context, List<SshKeysKeysItem> held) => SettingsList(
    children: [
      ListenableBuilder(
        listenable: widget.sharing,
        builder: (context, _) => _agent(widget.sharing.now?.keys),
      ),
      GrantGroup(
        title: 'Keys it offers',
        vault: widget.vault,
        grants: [for (final key in held) _of(key)],
        whole: 'Every key',
        empty: 'No key is offered',
        addLabel: 'Add a key',
        onAdd: () => _add(held),
        onRemove: (grant) => change(
          () => _core.saveSshKeys([...held.where((key) => _of(key) != grant)]),
        ),
        below: (grant) =>
            _ask(held, held.firstWhere((key) => _of(key) == grant)),
      ),
    ],
  );

  Widget _agent(SharingKeys? served) {
    final on = served?.on ?? false;
    return SettingsGroup(
      title: 'SSH keys',
      children: [
        SettingsSwitch(
          title: 'Let programs sign in with your SSH keys',
          description:
              'While Guácara is open it is an SSH agent for this computer: ssh and git sign in with a key kept in a '
              'vault, and never get the key itself. It offers only the keys below, and none from a vault that is '
              'locked.',
          value: on,
          onChanged: served == null ? null : _serve,
        ),
        if (on)
          ServedRow(
            at: served?.at,
            why: served?.why,
            answering: 'Where programs find it',
            onRetry: () => _serve(true),
          ),
        if (on && served?.at != null)
          const SettingsRow(
            title: 'When a program does not find it',
            description:
                'Give it that text: as SSH_AUTH_SOCK in its environment, or as IdentityAgent in the configuration of '
                'ssh.',
          ),
      ],
    );
  }

  Widget _ask(List<SshKeysKeysItem> held, SshKeysKeysItem key) =>
      SettingsSwitch(
        key: ValueKey('ask ${key.vault}/${key.item ?? ''}'),
        title: 'Ask me each time',
        description: key.ask ? null : 'Any program of yours can sign in with it, unseen, while its vault is open.',
        indented: true,
        value: key.ask,
        onChanged: (ask) => change(
          () => _core.saveSshKeys([
            for (final each in held)
              if (each == key)
                SshKeysKeysItem(vault: key.vault, item: key.item, ask: ask)
              else
                each,
          ]),
        ),
      );
}
