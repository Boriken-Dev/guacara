import 'dart:convert';

import 'package:caney/caney.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'look.dart';
import 'src/about.dart';
import 'src/browsers.dart';
import 'src/login_setting.dart';

/// What the person may choose, as a JSON Schema: a property more here is a setting more on the page, checked and kept.
const _schema = {
  'type': 'object',
  'properties': {
    'away': {
      'type': 'string',
      'title': 'Lock the vaults',
      'description': 'Locks every vault while you are away. The computer going to sleep counts as the screen locking. Browsers and paired machines get nothing from a locked one.',
      'oneOf': [
        {'const': 'never', 'title': 'Only when I lock them'},
        {'const': 'locked', 'title': 'When the screen locks'},
        {
          'const': '5',
          'title': 'When the screen locks, or after 5 minutes without a touch',
        },
        {
          'const': '15',
          'title': 'When the screen locks, or after 15 minutes without a touch',
        },
        {
          'const': '60',
          'title': 'When the screen locks, or after an hour without a touch',
        },
      ],
      'default': '15',
    },
  },
};

/// What the person chose for the whole app.
class Settings extends ChangeNotifier {
  Settings(this._store) {
    _read(_store.readNow());
    fields.addListener(_changed);
  }

  /// The look and the mode, light or dark, each a choice of its own.
  late final appearance = Appearance(
    looks: looks,
    words: words,
    choice: AppearanceChoice.fromMap(_kept),
    onChanged: (to) {
      _kept.addAll(to.toMap());
      _keep();
    },
  );

  final SyncLayoutStore _store;

  /// What was read or written last.
  String? _text;

  /// What the page draws. Its words are English: for another language give it a `FormWords` of the app's.
  final fields = FormModel(schema: _schema);

  /// Each setting that passed its check last, by its name in the schema, and the person's own keys.
  Map<String, Object?> _kept = {};

  /// Whether the vaults are locked while the person is away: as the screen locks or the computer sleeps, and after
  /// [awayAfter] without a touch.
  bool get locksAway => _kept['away'] != 'never';

  /// How long without a touch counts as away; null when only the screen's lock and a sleep do.
  Duration? get awayAfter => switch (_kept['away']) {
    'never' || 'locked' => null,
    final Object? kept => Duration(
      minutes: switch (kept) {
        '5' => 5,
        '60' => 60,
        _ => 15,
      },
    ),
  };

  /// The person's own keys, by shortcut.
  Map<String, String> get keys =>
      _kept['keys'] as Map<String, String>? ?? const {};
  set keys(Map<String, String> to) {
    _kept['keys'] = to;
    _keep();
  }

  /// Whether paired browsers may ask for logins: off until the person turns it on.
  bool get browsers => _kept['browsers'] == true;
  set browsers(bool to) {
    _kept['browsers'] = to;
    _keep();
  }

  void _read(String? text) {
    _text = text;
    try {
      final kept = jsonDecode(text ?? '{}') as Map<String, Object?>;
      kept['keys'] = Map<String, String>.from(kept['keys'] as Map? ?? const {});
      // Before there were looks, `theme` held the mode.
      if (kept.remove('theme') case final mode
          when mode == 'light' || mode == 'dark') {
        kept['mode'] ??= mode;
      }
      _kept = kept;
      for (final name in fields.schema.memberKeys) {
        final value = kept[name];
        if (value == null) {
          fields.remove(name);
        } else {
          fields.setValue(name, value);
        }
      }
    } on Object catch (error) {
      debugPrint('The settings could not be read: $error');
    }
  }

  /// Takes what the store has now, where another tab has changed it.
  void take() {
    final text = _store.readNow();
    if (text == _text) return;
    fields.removeListener(_changed);
    _read(text);
    fields.addListener(_changed);
    appearance.choice = AppearanceChoice.fromMap(_kept);
    notifyListeners();
  }

  // One that does not pass stays on the page with what is wrong with it, and what was kept of it stays kept.
  void _changed() {
    final problems = fields.check(), now = fields.value();
    for (final name in fields.schema.memberKeys) {
      if (!problems.containsKey(name)) _kept[name] = now[name];
    }
    _keep();
  }

  Future<void> _keep() async {
    notifyListeners();
    final text = _text = jsonEncode(_kept);
    try {
      await _store.write(text);
    } on Object catch (error) {
      debugPrint('The settings could not be kept: $error');
    }
  }

  @override
  void dispose() {
    appearance.dispose();
    fields.dispose();
    super.dispose();
  }

  /// `Mod` is Cmd on a Mac and Ctrl elsewhere.
  ShortcutTable get shortcuts => ShortcutTable(const [
    ShortcutSpec(id: 'find', what: 'Find a command', keys: 'Mod+K'),
    ShortcutSpec(id: 'search', what: 'Search the items', keys: 'Mod+F'),
    ShortcutSpec(id: 'lock', what: 'Lock the vault shown', keys: 'Mod+L'),
    ShortcutSpec(id: 'add', what: 'Add an item', keys: 'Mod+N'),
    ShortcutSpec.note(id: 'open', what: 'Open the item chosen', shown: 'Enter'),
    ShortcutSpec(id: 'settings', what: 'Open the settings', keys: 'Mod+,'),
    // Taken from every other program, so it has no keys until the person gives it some.
    ShortcutSpec.anywhere(id: 'quick', what: 'Quick search, in any program'),
  ], overrides: keys);
}

/// A page of the settings.
enum SettingsPart {
  general('General', Icons.tune),
  sshKeys('SSH keys', Icons.vpn_key_outlined),
  machines('Other machines', Icons.devices_outlined),
  programs('Other programs', Icons.apps_outlined),
  agents('Agents', Icons.smart_toy_outlined),
  providers('Providers', Icons.extension_outlined);

  const SettingsPart(this.label, this.icon);

  final String label;
  final IconData icon;
}

/// The pages of the settings, one chosen.
class SettingsPane extends StatelessWidget {
  const SettingsPane(this.chosen, {super.key});

  final ValueNotifier<SettingsPart> chosen;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder(
    valueListenable: chosen,
    builder: (context, now, _) => SidePane(
      title: 'Settings',
      body: ListView(
        padding: const EdgeInsets.symmetric(horizontal: 8),
        children: [
          for (final page in SettingsPart.values)
            SideRow(
              leading: Icon(page.icon, size: 18),
              title: page.label,
              selected: page == now,
              onTap: () => chosen.value = page,
            ),
        ],
      ),
    ),
  );
}

/// The page of the app's own settings.
class SettingsPage extends StatelessWidget {
  const SettingsPage(this.settings, {super.key, this.link, this.login});

  final Settings settings;

  /// The browser link; null leaves its part out.
  final BrowserLink? link;

  /// The start at sign-in; null leaves its part out.
  final LoginStart? login;

  @override
  Widget build(BuildContext context) => ListView(
    padding: const EdgeInsets.all(24),
    children: [
      AppearanceSettings(appearance: settings.appearance),
      const SizedBox(height: 24),
      SettingsGroup(
        title: 'While you are away',
        children: [
          IntakeFormView(
            model: settings.fields,
            fieldBuilder: _field,
            frame: _row,
          ),
        ],
      ),
      if (link case final link?) ...[
        const SizedBox(height: 24),
        BrowserSettings(settings: settings, link: link),
      ],
      const SizedBox(height: 24),
      ListenableBuilder(
        listenable: settings,
        builder: (context, _) => ShortcutSettings(
          title: 'Shortcuts',
          table: settings.shortcuts,
          onChanged: (to) => settings.keys = to,
        ),
      ),
      const SizedBox(height: 24),
      SettingsGroup(
        title: 'With the window closed',
        children: [
          if (login case final login?) LoginSetting(login),
          const SettingsRow(
            title: 'Guácara goes on',
            description:
                'Its icon in the tray opens it again, and browsers, programs and machines are answered meanwhile. The '
                'vaults stay as they are until they lock. Where the desktop has no tray the window is minimised.',
            control: OutlinedButton(
              onPressed: quitApp,
              child: Text('Quit Guácara'),
            ),
          ),
        ],
      ),
      const SizedBox(height: 24),
      const SettingsGroup(
        title: 'Secrets on this screen',
        children: [
          SettingsRow(
            title: 'Revealing',
            description:
                'A secret is read from its store when you reveal it, and hidden again after 30 seconds or when you '
                'leave the item.',
          ),
          SettingsRow(
            title: 'Copying',
            description:
                'A copied secret is marked private, so the clipboard history and the cloud clipboard skip it. '
                'It is cleared after 30 seconds, and as a vault locks or you quit Guácara, unless you copied something '
                'else meanwhile. If Guácara crashes or is ended by force, it stays.',
          ),
        ],
      ),
      const SizedBox(height: 24),
      const AboutGuacara(),
    ],
  );

  /// A choice and a switch are caney's; the form's own control stands for every other kind.
  static Widget _field(
    BuildContext context,
    FormFieldSlot slot,
    Widget standard,
  ) {
    final schema = slot.schema;
    final value = slot.isHeld ? slot.value : schema.defaultValue;
    if (schema.isBool) {
      return SettingsSwitch(
        title: slot.title,
        description: _help(slot),
        value: value == true,
        onChanged: slot.setValue,
      );
    }
    if (schema.choices case final choices?) {
      return _row(
        context,
        slot,
        SegmentedChoice(
          label: slot.title,
          compact: true,
          options: [
            for (final each in choices)
              SegmentOption(value: each, label: schema.labelOf(each)),
          ],
          selected: value,
          onChanged: slot.setValue,
        ),
      );
    }
    return standard;
  }

  static String? _help(FormFieldSlot slot) =>
      slot.help.isEmpty ? null : slot.help;

  static Widget _row(
    BuildContext context,
    FormFieldSlot slot,
    Widget control,
  ) => SettingsRow(
    title: slot.title,
    description: _help(slot),
    content: switch (slot.problem) {
      final problem? => Text(
        problem,
        style: TextStyle(color: Theme.of(context).colorScheme.error),
      ),
      null => null,
    },
    controlSaysTitle: true,
    control: control,
  );
}
