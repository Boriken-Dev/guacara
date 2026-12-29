import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';

/// Runs a change of the library's settings and says what it had against it. True when it was made.
Future<bool> keep(
  BuildContext context,
  Future<InstanceSaved> Function() change,
) async {
  String why;
  try {
    final answer = await change();
    if (answer.done) return true;
    why = answer.why ?? answer.outcome.name;
  } on CoreFailure catch (failure) {
    why = failure.message;
  }
  if (context.mounted) {
    ShellNotices.maybeOf(context)
        ?.show('Not changed: $why', kind: NoticeKind.error);
  }
  return false;
}

/// A page of the settings over something the library keeps: read when it opens and after each change, so what is on
/// screen is what the library holds.
abstract class LoadedPageState<W extends StatefulWidget, T> extends State<W> {
  T? _held;
  String? _failed;

  Future<T> read();

  Widget page(BuildContext context, T held);

  @override
  void initState() {
    super.initState();
    load();
  }

  Future<void> load() async {
    T? now;
    String? failed;
    try {
      now = await read();
    } on CoreFailure catch (failure) {
      failed = failure.message;
    }
    if (!mounted) return;
    setState(() {
      _held = now ?? _held;
      _failed = failed;
    });
  }

  /// Makes a change and reads again, whether it was made or not.
  Future<bool> change(Future<InstanceSaved> Function() make) async {
    final made = await keep(context, make);
    await load();
    return made;
  }

  @override
  Widget build(BuildContext context) => switch ((_held, _failed)) {
    (final T held, _) => page(context, held),
    (_, final failed?) => EmptyState(
      icon: Icons.error_outline,
      title: 'This could not be read',
      body: failed,
      problem: true,
      actions: [TextButton(onPressed: load, child: const Text('Try again'))],
    ),
    _ => const Center(child: CircularProgressIndicator()),
  };
}

/// Groups of settings under each other.
class SettingsList extends StatelessWidget {
  const SettingsList({super.key, required this.children});

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => SingleChildScrollView(
    padding: const EdgeInsets.all(24),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 24,
      children: children,
    ),
  );
}

/// Whether something the person turned on answers: where, or why not with a button that tries again.
class ServedRow extends StatelessWidget {
  const ServedRow({
    super.key,
    required this.at,
    required this.why,
    required this.answering,
    required this.onRetry,
  });

  /// Where it answers, as the library says it; null while it does not.
  final String? at;
  final String? why;

  /// What stands over [at].
  final String answering;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) => switch ((at, why)) {
    (_, final why?) => SettingsRow(
      title: 'It does not run',
      content: Text(
        why,
        style: TextStyle(color: LookTokens.of(context).danger),
      ),
      control: TextButton(onPressed: onRetry, child: const Text('Try again')),
    ),
    (final at?, _) => SettingsRow(
      title: answering,
      content: SelectableText(at, style: monospace(context)),
    ),
    _ => const SettingsRow(title: 'Starting'),
  };
}

/// The names of one list, each with its Remove, and a field for another.
List<Widget> nameRows({
  required String of,
  required List<String> names,
  required TextEditingController typed,
  required String none,
  required String another,
  required String about,
  required String label,
  required String add,
  required Future<void> Function(List<String> names) save,
}) {
  void keep() {
    final name = typed.text.trim();
    if (name.isEmpty) return;
    typed.clear();
    if (!names.contains(name)) save([...names, name]);
  }

  return [
    for (final name in names)
      SettingsRow(
        key: ValueKey('$of $name'),
        title: name,
        indented: true,
        control: TextButton(
          onPressed: () => save([...names.where((each) => each != name)]),
          child: Text('Remove', semanticsLabel: 'Remove $name'),
        ),
      ),
    SettingsRow(
      title: names.isEmpty ? none : another,
      description: about,
      indented: true,
      below: Padding(
        padding: const EdgeInsets.only(top: 8),
        child: Row(
          children: [
            Expanded(
              child: TextField(
                key: Key('add-$of'),
                controller: typed,
                autocorrect: false,
                enableSuggestions: false,
                onSubmitted: (_) => keep(),
                decoration: InputDecoration(
                  isDense: true,
                  labelText: label,
                  border: const OutlineInputBorder(),
                ),
              ),
            ),
            const SizedBox(width: 8),
            TextButton(onPressed: keep, child: Text(add)),
          ],
        ),
      ),
    ),
  ];
}

/// The style of a path, an address or an id.
TextStyle? monospace(BuildContext context) => Theme.of(context)
    .textTheme
    .bodySmall
    ?.copyWith(
      fontFamily: 'monospace',
      fontFamilyFallback: const ['Consolas', 'Menlo'],
    );
