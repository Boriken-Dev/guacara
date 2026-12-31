import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'settings.dart';
import 'src/agents.dart';
import 'src/brand.dart';
import 'src/browsers.dart';
import 'src/core/core.dart';
import 'src/instance_dialog.dart';
import 'src/item_dialog.dart';
import 'src/machines.dart';
import 'src/programs.dart';
import 'src/network.dart';
import 'src/providers.dart';
import 'src/quick.dart';
import 'src/questions.dart';
import 'src/scripts.dart';
import 'src/sharing.dart';
import 'src/ssh_keys.dart';
import 'src/tray.dart';
import 'src/vault.dart';

/// The app's window: the vaults and their items, the settings, the shortcuts and the command palette.
class Shell extends StatefulWidget {
  const Shell({
    super.key,
    required this.settings,
    required this.layout,
    required this.routes,
    required this.vault,
    required this.link,
    required this.sharing,
    required this.quick,
    this.login,
  });

  final Settings settings;
  final ShellLayout layout;
  final ShellRoutes routes;
  final Vault vault;
  final BrowserLink link;
  final SharingLink sharing;
  final QuickSearch quick;

  /// The start at sign-in; null offers none.
  final LoginStart? login;

  @override
  State<Shell> createState() => _ShellState();
}

class _ShellState extends State<Shell> {
  final _frame = ShellFrameController();
  final _search = FocusNode(debugLabel: 'search');

  /// The page of the settings that is open.
  final _page = ValueNotifier(SettingsPart.general);

  Vault get vault => widget.vault;

  late final _sections = [
    AppSection(
      id: 'vault',
      label: 'Vaults',
      icon: Icons.shield_outlined,
      side: (_) => InstancesPane(vault: vault, search: _search),
      sideMin: 220,
      main: (_) => ItemsPage(vault: vault, layout: widget.layout),
    ),
    AppSection(
      id: 'settings',
      label: 'Settings',
      icon: Icons.settings_outlined,
      atFoot: true,
      side: (_) => SettingsPane(_page),
      sideMin: 180,
      main: (_) => ValueListenableBuilder(
        valueListenable: _page,
        builder: (context, page, _) => switch (page) {
          SettingsPart.general => SettingsPage(
            widget.settings,
            link: widget.link,
            login: widget.login,
          ),
          SettingsPart.sshKeys => SshKeysPage(
            vault: vault,
            sharing: widget.sharing,
          ),
          SettingsPart.machines => MachinesPage(
            vault: vault,
            sharing: widget.sharing,
          ),
          SettingsPart.programs => ProgramsPage(
            vault: vault,
            sharing: widget.sharing,
          ),
          SettingsPart.scripts => ScriptsPage(
            vault: vault,
            sharing: widget.sharing,
          ),
          SettingsPart.agents => AgentsPage(vault: vault),
          SettingsPart.providers => ProvidersPage(vault: vault),
          SettingsPart.network => NetworkPage(vault: vault),
        },
      ),
    ),
  ];

  @override
  void dispose() {
    _search.dispose();
    _page.dispose();
    super.dispose();
  }

  /// The section in the address, else the one shown last.
  String get _section {
    final id = widget.routes.section ?? widget.layout.section;
    return _sections.any((each) => each.id == id) ? id! : _sections.first.id;
  }

  void _go(String id) {
    widget.layout.select(id);
    widget.routes.go(id);
  }

  void _focusSearch() {
    _go('vault');
    _search.requestFocus();
  }

  void _lock() {
    if (vault.row case final row?
        when row.state == InstanceRowState.unlocked && row.canLock == true) {
      vault.lock(row.name);
    }
  }

  void _add() {
    _go('vault');
    addItem(context, vault);
  }

  void _find() {
    final keys = widget.settings.shortcuts;
    final rows = vault.rows ?? const <InstanceRow>[];
    final open = vault.row;
    vault.conceal();
    showCommandPalette(
      context,
      items: [
        CommandItem(
          label: 'Search the items',
          detail: keys.keys('search'),
          icon: Icons.search,
          run: _focusSearch,
        ),
        if (open != null &&
            open.state == InstanceRowState.unlocked &&
            open.canLock == true)
          CommandItem(
            label: 'Lock ${open.name}',
            detail: keys.keys('lock'),
            icon: Icons.lock_outline,
            run: _lock,
          ),
        if (open != null &&
            open.state == InstanceRowState.unlocked &&
            open.canWrite == true)
          CommandItem(
            label: 'Add an item to ${open.name}',
            detail: keys.keys('add'),
            icon: Icons.add,
            run: _add,
          ),
        if (vault.item != null)
          CommandItem(
            label: 'Close the item',
            icon: Icons.close,
            run: () => vault.chooseItem(null),
          ),
        CommandItem(
          label: 'Add a vault',
          icon: Icons.add_box_outlined,
          run: () => addInstance(context, vault),
        ),
        for (final row in rows)
          CommandItem(
            label: 'Show ${row.name}',
            detail: stateLabel(row.state),
            icon: Icons.shield_outlined,
            group: 'Vaults',
            run: () {
              _go('vault');
              vault.choose(row.name);
            },
          ),
        for (final row in rows)
          if (row.state == InstanceRowState.unlocked && row.canLock == true)
            CommandItem(
              label: 'Lock ${row.name}',
              icon: Icons.lock_outline,
              group: 'Vaults',
              run: () => vault.lock(row.name),
            ),
        CommandItem(
          label: 'Open the settings',
          detail: keys.keys('settings'),
          icon: Icons.settings_outlined,
          run: () => _go('settings'),
        ),
        const CommandItem(
          label: 'Quit Guácara',
          icon: Icons.power_settings_new,
          run: quitApp,
        ),
        for (final page in SettingsPart.values.skip(1))
          CommandItem(
            label: 'Settings: ${page.label}',
            icon: page.icon,
            group: 'Settings',
            run: () {
              _page.value = page;
              _go('settings');
            },
          ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: Listenable.merge([widget.routes, widget.settings]),
    builder: (context, _) {
      final shortcuts = widget.settings.shortcuts;
      return CallbackShortcuts(
        bindings: shortcuts.bindings({
          'find': _find,
          'search': _focusSearch,
          'lock': _lock,
          'add': _add,
          'settings': () => _go('settings'),
        }),
        child: Questions(
          link: widget.link,
          sharing: widget.sharing,
          vault: vault,
          child: TrayIcon(
            vault: vault,
            link: widget.link,
            sharing: widget.sharing,
            quick: widget.quick,
            onSearch: _focusSearch,
            onSettings: () => _go('settings'),
            child: ShellFrame(
              controller: _frame,
              layout: widget.layout,
              // Two sections: the narrow rail at every width leaves the room to the vaults.
              breakpoints: const ShellBreakpoints(
                compact: 600,
                wide: double.infinity,
              ),
              sections: _sections,
              section: _section,
              onSection: _go,
              topBar: Material(
                color: ShellLook.of(context).bar,
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 16,
                    vertical: 4,
                  ),
                  child: Row(
                    children: [
                      const GuacaraMark(size: 20),
                      const SizedBox(width: 8),
                      const Expanded(child: Text('Guácara')),
                      ToolButton(
                        icon: Icons.search,
                        tooltip: 'Find a command',
                        keys: shortcuts.keys('find'),
                        onPressed: _find,
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      );
    },
  );
}
