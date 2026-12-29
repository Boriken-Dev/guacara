import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';
import 'dialogs.dart';
import 'line_paste.dart';
import 'secret_copy.dart';
import 'vault.dart';

/// Asks for a new item of the vault chosen and writes it.
Future<void> addItem(BuildContext context, Vault vault) async {
  final row = vault.row;
  if (row == null || row.canWrite != true) return;
  final reference = await showVaultDialog<String>(
    context,
    vault,
    maxWidth: 640,
    label: 'Add an item',
    dismissible: notFromOutside,
    builder: (context) => ItemDialog(vault: vault, instance: row.name),
  );
  if (reference == null) return;
  await vault.load(row.name);
  vault.chooseItem(reference);
}

/// Changes [item]. A secret field is written only when a new value is typed.
Future<bool?> editItem(
  BuildContext context,
  Vault vault,
  Item item,
  Map<String, String> public,
) async {
  final row = vault.row;
  if (row == null) return false;
  final reference = await showVaultDialog<String>(
    context,
    vault,
    maxWidth: 640,
    label: 'Edit ${item.title ?? item.id}',
    dismissible: notFromOutside,
    builder: (context) => ItemDialog(
      vault: vault,
      instance: row.name,
      item: item,
      public: public,
    ),
  );
  return reference != null;
}

/// One field in the form. A stored secret's value is never here: [value] holds only what is typed.
class _Field {
  _Field({
    String name = '',
    String value = '',
    this.public = false,
    this.stored = false,
  }) : name = TextEditingController(text: name),
       value = TextEditingController(text: value),
       initial = value,
       lines = hasLines(value);

  final TextEditingController name, value;
  final String initial;
  bool public;

  /// It is in the store already: its name is fixed.
  final bool stored;
  bool dropped = false;
  bool shown = false;

  /// Its value may hold line breaks. A hidden one is then not typed in: Flutter hides only a field of one line, and takes
  /// the line breaks from what is typed there.
  bool lines;

  bool get hidden => !public && !shown;

  bool get changed => !stored || value.text != initial;

  void dispose() {
    value
      ..clear()
      ..dispose();
    name.dispose();
  }
}

/// The kinds of item offered by name; any other is typed.
const _kinds = [
  ('login', 'Login'),
  ('note', 'Note'),
  ('token', 'Token'),
  ('card', 'Card'),
  ('identity', 'Identity'),
  ('key', 'Key'),
];

/// The choice that opens a text box for a kind of one's own.
const _other = 'other';

/// The title, kind, hosts and fields of an item, with a password generator.
class ItemDialog extends StatefulWidget {
  const ItemDialog({
    super.key,
    required this.vault,
    required this.instance,
    this.item,
    this.public = const {},
  });

  final Vault vault;
  final String instance;

  /// The item changed; null for a new one.
  final Item? item;

  /// The values of its public fields.
  final Map<String, String> public;

  @override
  State<ItemDialog> createState() => _ItemDialogState();
}

class _ItemDialogState extends State<ItemDialog> {
  late final _title = TextEditingController(text: widget.item?.title ?? '');
  late final String _firstKind = widget.item?.kind ?? 'login';
  late String _choice = _kinds.any((kind) => kind.$1 == _firstKind)
      ? _firstKind
      : _other;
  late final _kind = TextEditingController(
    text: _choice == _other ? _firstKind : '',
  );
  late final List<TextEditingController> _hosts = [
    for (final host in widget.item?.hosts ?? const <String>[])
      TextEditingController(text: host),
    if (widget.item == null) TextEditingController(),
  ];
  late final List<_Field> _fields = widget.item == null
      ? [_Field(name: 'username', public: true), _Field(name: 'password')]
      : [
          for (final field in widget.item!.fields ?? const <ItemFieldsItem>[])
            _Field(
              name: field.name,
              value: field.public == true
                  ? widget.public[field.name] ?? ''
                  : '',
              public: field.public == true,
              stored: true,
            ),
        ];

  /// The folder it sits in, as people write a place; the first of its places, or the folder chosen for a new one.
  late final String _firstFolder =
      widget.item?.places?.firstOrNull?.text ??
      (widget.item == null && widget.vault.instance == widget.instance
          ? widget.vault.place?.text
          : null) ??
      '';
  late final _folder = TextEditingController(text: _firstFolder);
  String? _said;
  var _busy = false;

  /// Whether the vault keeps where an item sits, so the form asks for its folder.
  bool get _places =>
      widget.vault.rowOf(widget.instance)?.canWritePlaces == true;

  @override
  void dispose() {
    for (final field in _fields) {
      field.dispose();
    }
    _title.dispose();
    _folder.dispose();
    _kind.dispose();
    for (final host in _hosts) {
      host.dispose();
    }
    super.dispose();
  }

  Future<void> _generate(_Field field) async {
    final value = await showVaultDialog<String>(
      context,
      widget.vault,
      maxWidth: 420,
      builder: (context) => _Generator(core: widget.vault.core),
    );
    if (value == null || !mounted) return;
    setState(() {
      field.lines = false;
      field.value.text = value;
    });
  }

  Future<void> _save() async {
    final item = widget.item;
    final names = <String>{};
    for (final field in _fields.where((f) => !f.dropped)) {
      final name = field.name.text.trim();
      if (name.isEmpty) {
        setState(() => _said = 'Every field needs a name.');
        return;
      }
      if (!names.add(name)) {
        setState(() => _said = 'Two fields are named "$name".');
        return;
      }
      if (!field.stored && field.value.text.isEmpty) {
        setState(() => _said = 'The field "$name" has no value.');
        return;
      }
    }
    if (_title.text.trim().isEmpty) {
      setState(() => _said = 'Give the item a title.');
      return;
    }
    final hosts = [
      for (final host in _hosts)
        if (host.text.trim().isNotEmpty) host.text.trim(),
    ];
    final kind = (_choice == _other ? _kind.text : _choice).trim();
    final folder = _folder.text.trim();
    // Only a folder changed is sent; the item's other places stay with it.
    final places = !_places || (item != null && folder == _firstFolder)
        ? null
        : item == null && folder.isEmpty
        ? null
        : [
            if (folder.isNotEmpty) folder,
            for (final at in (item?.places ?? const <ItemPlace>[]).skip(1))
              ?at.text,
          ];
    final request = Writing(
      item: item?.id,
      title: _title.text.trim(),
      kind: kind.isEmpty ? null : kind,
      hosts: hosts,
      places: places,
      fields: [
        for (final field in _fields)
          if (!field.dropped && field.changed && field.value.text.isNotEmpty)
            WritingFieldsItem(
              name: field.name.text.trim(),
              value: field.value.text,
              public: field.public,
            ),
      ],
      drop: [
        for (final field in _fields)
          if (field.dropped && field.stored) field.name.text,
      ],
      expect: item?.revision,
      createOnly: item == null,
    );
    setState(() {
      _busy = true;
      _said = null;
    });
    final Wrote answer;
    try {
      answer = await widget.vault.core.write(widget.instance, request);
    } on CoreFailure catch (failure) {
      if (mounted) {
        setState(() {
          _busy = false;
          _said = failure.message;
        });
      }
      return;
    }
    if (!mounted) return;
    if (answer.done) {
      final id = answer.item ?? item?.id ?? '';
      Navigator.of(context).pop('secret:${widget.instance}/$id');
      return;
    }
    setState(() {
      _busy = false;
      _said = switch (answer.outcome) {
        Outcome.conflict => 'Not saved: it was changed elsewhere meanwhile. Close this and open it again.',
        _ => 'Not saved: ${answer.why ?? answer.outcome.name}',
      };
    });
  }

  @override
  Widget build(BuildContext context) {
    final look = LookTokens.of(context);
    final theme = Theme.of(context);
    final item = widget.item;
    return ShellDialog(
      title: item == null ? 'Add an item' : 'Edit ${item.title ?? item.id}',
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          TextField(
            key: const Key('item-title'),
            controller: _title,
            autofocus: true,
            decoration: const InputDecoration(
              labelText: 'Title',
              border: OutlineInputBorder(),
            ),
          ),
          const SizedBox(height: 12),
          Text('Kind', style: theme.textTheme.labelLarge),
          const SizedBox(height: 6),
          SegmentedChoice<String>(
            label: 'Kind',
            options: [
              for (final (value, label) in _kinds)
                SegmentOption(value: value, label: label),
              const SegmentOption(value: _other, label: 'Other\u2026'),
            ],
            selected: _choice,
            onChanged: (to) => setState(() => _choice = to),
          ),
          if (_choice == _other) ...[
            const SizedBox(height: 8),
            TextField(
              key: const Key('item-kind'),
              controller: _kind,
              autofocus: true,
              decoration: const InputDecoration(
                labelText: 'Other kind',
                helperText: 'A word for it, such as server or wifi',
                isDense: true,
                border: OutlineInputBorder(),
              ),
            ),
          ],
          if (_places) ...[
            const SizedBox(height: 16),
            _FolderField(
              controller: _folder,
              folders: [
                for (final place in widget.vault.placesOf(widget.instance))
                  if (place.writable != false) ?place.text,
              ],
            ),
          ],
          const SizedBox(height: 16),
          Row(
            children: [
              Expanded(child: Text('Hosts', style: theme.textTheme.labelLarge)),
              ToolButton(
                icon: Icons.add,
                tooltip: 'Add a host',
                onPressed: () =>
                    setState(() => _hosts.add(TextEditingController())),
              ),
            ],
          ),
          Text(
            'Where this item is used',
            style: theme.textTheme.bodySmall?.copyWith(color: look.muted),
          ),
          const SizedBox(height: 6),
          for (final (index, host) in _hosts.indexed)
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Row(
                children: [
                  Expanded(
                    child: TextField(
                      key: Key('host-$index'),
                      controller: host,
                      decoration: const InputDecoration(
                        labelText: 'Host',
                        isDense: true,
                        border: OutlineInputBorder(),
                      ),
                    ),
                  ),
                  ToolButton(
                    icon: Icons.close,
                    tooltip: 'Remove this host',
                    onPressed: () => setState(() {
                      _hosts.removeAt(index).dispose();
                    }),
                  ),
                ],
              ),
            ),
          const SizedBox(height: 16),
          Text('Fields', style: theme.textTheme.labelLarge),
          const SizedBox(height: 8),
          for (final (index, field) in _fields.indexed)
            if (!field.dropped) _row(context, index, field),
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: TextButton.icon(
              onPressed: () => setState(() => _fields.add(_Field())),
              icon: const Icon(Icons.add),
              label: const Text('Add a field'),
            ),
          ),
          if (_said case final said?) ...[
            const SizedBox(height: 8),
            Text(said, style: TextStyle(color: look.danger)),
          ],
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: _busy ? null : _save,
          child: Text(item == null ? 'Add' : 'Save'),
        ),
      ],
    );
  }

  Widget _row(BuildContext context, int index, _Field field) => Padding(
    padding: const EdgeInsets.only(bottom: 10),
    child: Row(
      children: [
        SizedBox(
          width: 150,
          child: TextField(
            key: Key('field-name-$index'),
            controller: field.name,
            readOnly: field.stored,
            decoration: const InputDecoration(
              labelText: 'Name',
              isDense: true,
              border: OutlineInputBorder(),
            ),
          ),
        ),
        const SizedBox(width: 8),
        Expanded(
          child: SecretCopies(
            isSecret: !field.public,
            child: LinePaste(
              onLines: (value) => setState(() {
                field.lines = true;
                field.value.value = value;
              }),
              child: TextField(
                key: Key('field-value-$index'),
                controller: field.value,
                contextMenuBuilder: field.public ? plainMenu : secretMenu,
                obscureText: field.hidden,
                readOnly: field.lines && field.hidden,
                minLines: field.lines && !field.hidden ? 3 : 1,
                maxLines: field.lines && !field.hidden ? 8 : 1,
                enableSuggestions: false,
                autocorrect: false,
                decoration: InputDecoration(
                  labelText: 'Value',
                  isDense: true,
                  hintText: field.stored && !field.public
                      ? 'Kept as it is; type to replace'
                      : null,
                  floatingLabelBehavior: field.stored && !field.public
                      ? FloatingLabelBehavior.always
                      : null,
                  helperText: field.lines && field.hidden
                      ? 'Several lines: show it to change it'
                      : null,
                  border: const OutlineInputBorder(),
                  suffixIcon: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      if (!field.lines)
                        IconButton(
                          tooltip: 'Write several lines',
                          icon: const Icon(Icons.notes, size: 18),
                          onPressed: () => setState(() {
                            field.lines = true;
                            field.shown = !field.public;
                          }),
                        ),
                      if (!field.public)
                        IconButton(
                          tooltip: field.shown ? 'Hide' : 'Show what is typed',
                          icon: Icon(
                            field.shown
                                ? Icons.visibility_off_outlined
                                : Icons.visibility_outlined,
                            size: 18,
                          ),
                          onPressed: () =>
                              setState(() => field.shown = !field.shown),
                        ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
        ToolButton(
          icon: Icons.casino_outlined,
          tooltip: 'Generate a password',
          onPressed: field.public ? null : () => _generate(field),
        ),
        _SecretSwitch(
          secret: !field.public,
          onChanged: field.stored
              ? null
              : (on) => setState(() => field.public = !on),
        ),
        ToolButton(
          icon: Icons.close,
          tooltip: 'Remove the field',
          onPressed: () => setState(() {
            if (field.stored) {
              field.dropped = true;
            } else {
              _fields.remove(field);
              field.dispose();
            }
          }),
        ),
      ],
    ),
  );
}

/// The folder an item sits in: one of the vault's, or a new one typed, written as `Work/Servers`.
class _FolderField extends StatefulWidget {
  const _FolderField({required this.controller, required this.folders});

  final TextEditingController controller;
  final List<String> folders;

  @override
  State<_FolderField> createState() => _FolderFieldState();
}

class _FolderFieldState extends State<_FolderField> {
  final _focus = FocusNode(debugLabel: 'folder');

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => RawAutocomplete<String>(
    textEditingController: widget.controller,
    focusNode: _focus,
    optionsBuilder: (typed) {
      final words = typed.text.toLowerCase();
      return widget.folders.where(
        (folder) => folder.toLowerCase().contains(words),
      );
    },
    fieldViewBuilder: (context, controller, focus, submit) => TextField(
      key: const Key('item-folder'),
      controller: controller,
      focusNode: focus,
      onSubmitted: (_) => submit(),
      decoration: const InputDecoration(
        labelText: 'Folder',
        helperText: 'One of the vault\'s folders, or a new one written as Work/Servers. Empty: at the top.',
        prefixIcon: Icon(Icons.folder_outlined, size: 18),
        border: OutlineInputBorder(),
      ),
    ),
    optionsViewBuilder: (context, choose, options) => Align(
      alignment: AlignmentDirectional.topStart,
      child: Material(
        elevation: 4,
        borderRadius: BorderRadius.circular(8),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxHeight: 240, maxWidth: 560),
          child: ListView(
            padding: const EdgeInsets.symmetric(vertical: 4),
            shrinkWrap: true,
            children: [
              for (final folder in options)
                ListTile(
                  dense: true,
                  leading: const Icon(Icons.folder_outlined, size: 18),
                  title: Text(folder),
                  onTap: () => choose(folder),
                ),
            ],
          ),
        ),
      ),
    ),
  );
}

/// The switch that makes a field's value dots; off, the value is public: shown without revealing, and searched.
class _SecretSwitch extends StatelessWidget {
  const _SecretSwitch({required this.secret, required this.onChanged});

  final bool secret;

  /// Null: the field is stored, and its mark stays.
  final ValueChanged<bool>? onChanged;

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: InkWell(
      onTap: onChanged == null ? null : () => onChanged!(!secret),
      borderRadius: BorderRadius.circular(8),
      child: Padding(
        padding: const EdgeInsets.only(left: 8),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Text('Secret'),
            const SizedBox(width: 4),
            Switch(value: secret, onChanged: onChanged),
          ],
        ),
      ),
    ),
  );
}

/// A password of the length and characters chosen, made by the library.
class _Generator extends StatefulWidget {
  const _Generator({required this.core});

  final Core core;

  @override
  State<_Generator> createState() => _GeneratorState();
}

class _GeneratorState extends State<_Generator> {
  var _length = 20.0;
  var _lower = true, _upper = true, _digits = true, _symbols = true;
  String? _value;
  String? _said;

  bool get _any => _lower || _upper || _digits || _symbols;

  @override
  void initState() {
    super.initState();
    _make();
  }

  @override
  void dispose() {
    _value = null;
    super.dispose();
  }

  Future<void> _make() async {
    if (!_any) {
      setState(() {
        _value = null;
        _said = 'Choose at least one kind.';
      });
      return;
    }
    try {
      final value = await widget.core.generate(
        Generating(
          length: _length.round(),
          lower: _lower,
          upper: _upper,
          digits: _digits,
          symbols: _symbols,
        ),
      );
      if (mounted) {
        setState(() {
          _value = value;
          _said = null;
        });
      }
    } on CoreFailure catch (failure) {
      if (mounted) {
        setState(() {
          _value = null;
          _said = failure.message;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    Widget check(String label, bool on, ValueChanged<bool> set) =>
        CheckboxListTile(
          dense: true,
          contentPadding: EdgeInsets.zero,
          title: Text(label),
          value: on,
          onChanged: (to) {
            setState(() => set(to ?? false));
            _make();
          },
        );
    return ShellDialog(
      title: 'Generate a password',
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SecretCopies(
            child: SelectableText(
              _value ?? '',
              key: const Key('generated'),
              contextMenuBuilder: secretMenu,
              style: theme.textTheme.titleMedium?.copyWith(
                fontFamily: 'monospace',
                fontFamilyFallback: const ['Consolas', 'Menlo'],
              ),
            ),
          ),
          if (_said case final said?)
            Text(said, style: TextStyle(color: LookTokens.of(context).danger)),
          const SizedBox(height: 12),
          Text('Length: ${_length.round()}'),
          Slider(
            value: _length,
            min: 8,
            max: 64,
            divisions: 56,
            label: '${_length.round()}',
            onChanged: (to) => setState(() => _length = to),
            onChangeEnd: (_) => _make(),
          ),
          check('a–z', _lower, (on) => _lower = on),
          check('A–Z', _upper, (on) => _upper = on),
          check('0–9', _digits, (on) => _digits = on),
          check('!@#\$%^&*', _symbols, (on) => _symbols = on),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        TextButton(onPressed: _make, child: const Text('Again')),
        FilledButton(
          onPressed: _value == null
              ? null
              : () => Navigator.of(context).pop(_value),
          child: const Text('Use it'),
        ),
      ],
    );
  }
}
