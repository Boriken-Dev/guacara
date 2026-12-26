import 'dart:async';

import 'package:caney/caney.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';
import 'vault.dart';
import 'secret_marks.dart';

/// How long the window waits between two questions to an instance that the system is unlocking.
const pollEvery = Duration(seconds: 1);

/// Unlocks a locked instance, drawn in place of its items: a password where it takes one, the form a provider asked
/// for, or a button that asks the system to show its own window.
class UnlockView extends StatefulWidget {
  const UnlockView({super.key, required this.vault, required this.row});

  final Vault vault;
  final InstanceRow row;

  @override
  State<UnlockView> createState() => _UnlockViewState();
}

class _UnlockViewState extends State<UnlockView> {
  final _password = TextEditingController();
  final _focus = FocusNode();
  FormModel? _form;
  String? _said;
  var _busy = false;
  Timer? _poll;

  InstanceRow get row => widget.row;

  @override
  void initState() {
    super.initState();
    if (row.pending == true) {
      _said = 'The last try asked for more. Unlock again to start over.';
    }
  }

  @override
  void dispose() {
    _poll?.cancel();
    _password
      ..clear()
      ..dispose();
    _focus.dispose();
    _form?.dispose();
    super.dispose();
  }

  Future<void> _unlock({bool system = false}) async {
    if (_busy) return;
    final form = _form;
    Object? input;
    if (form != null) {
      if (form.check().isNotEmpty) {
        setState(() => _said = 'Fill in what the form asks for.');
        return;
      }
      input = form.value();
    }
    final secret = system || form != null ? null : _password.text;
    if (secret != null && secret.isEmpty) {
      setState(() => _said = 'Type the password.');
      return;
    }
    setState(() {
      _busy = true;
      _said = null;
    });
    _password.clear();
    final UnlockAnswer answer;
    try {
      answer = await widget.vault.core.unlock(
        row.name,
        secret: secret,
        input: input,
      );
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
    setState(() => _busy = false);
    switch (answer.outcome) {
      case Outcome.done:
        _form?.dispose();
        _form = null;
        if (answer.row case final row?) await widget.vault.unlocked(row);
      case Outcome.waiting:
        setState(
          () => _said =
              answer.why ?? 'Waiting for you to answer the system\'s window.',
        );
        _waitForSystem();
      case Outcome.needsInput:
        final schema = answer.form;
        _form?.dispose();
        _form = schema is Map
            ? FormModel(schema: secretsOnFields(schema))
            : null;
        setState(
          () =>
              _said = answer.why ?? 'One more step: fill in what it asks for.',
        );
      case Outcome.refused:
        setState(
          () => _said =
              'Not unlocked: ${answer.why ?? 'the password was not accepted.'}',
        );
        _focus.requestFocus();
      default:
        setState(
          () =>
              _said = 'Could not unlock: ${answer.why ?? answer.outcome.name}.',
        );
    }
  }

  void _waitForSystem() {
    _poll?.cancel();
    _poll = Timer.periodic(pollEvery, (_) async {
      final InstanceRow now;
      try {
        now = await widget.vault.core.state(row.name);
      } on CoreFailure {
        return;
      }
      if (!mounted || now.state != InstanceRowState.unlocked) return;
      _poll?.cancel();
      await widget.vault.unlocked(now);
    });
    setState(() {});
  }

  void _cancel() {
    _poll?.cancel();
    setState(() {
      _poll = null;
      _said = 'Not unlocked: you stopped waiting.';
    });
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final look = LookTokens.of(context);
    final form = _form;
    final waiting = _poll?.isActive ?? false;
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(24),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 380),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Icon(Icons.lock_outline, size: 48, color: look.accent),
              const SizedBox(height: 12),
              Text(
                '${row.name} is locked',
                textAlign: TextAlign.center,
                style: theme.textTheme.titleLarge,
              ),
              const SizedBox(height: 4),
              Text(
                row.title ?? row.providerName,
                textAlign: TextAlign.center,
                style: theme.textTheme.bodyMedium?.copyWith(color: look.muted),
              ),
              const SizedBox(height: 24),
              if (form != null) ...[
                IntakeFormView(model: form, onSubmitted: (_) => _unlock()),
                const SizedBox(height: 16),
                FilledButton(
                  onPressed: _busy ? null : _unlock,
                  child: const Text('Continue'),
                ),
              ] else if (row.takesSecret == true) ...[
                TextField(
                  key: const Key('unlock-password'),
                  controller: _password,
                  focusNode: _focus,
                  autofocus: true,
                  obscureText: true,
                  enableSuggestions: false,
                  autocorrect: false,
                  // Read-only rather than disabled while a try runs: a disabled field drops its focus,
                  // and a refused password should leave the cursor in the field.
                  readOnly: _busy,
                  onSubmitted: (_) => _unlock(),
                  decoration: const InputDecoration(
                    labelText: 'Password',
                    border: OutlineInputBorder(),
                  ),
                ),
                const SizedBox(height: 16),
                FilledButton(
                  onPressed: _busy ? null : _unlock,
                  child: const Text('Unlock'),
                ),
              ] else if (waiting) ...[
                const Center(child: CircularProgressIndicator()),
                const SizedBox(height: 16),
                OutlinedButton(
                  onPressed: _cancel,
                  child: const Text('Stop waiting'),
                ),
              ] else ...[
                Text(
                  'Its store unlocks in a window of the system.',
                  textAlign: TextAlign.center,
                  style: theme.textTheme.bodyMedium,
                ),
                const SizedBox(height: 16),
                FilledButton(
                  onPressed: _busy ? null : () => _unlock(system: true),
                  child: const Text('Unlock with the system'),
                ),
              ],
              if (_busy) ...[
                const SizedBox(height: 16),
                const LinearProgressIndicator(),
              ],
              if (_said case final said?) ...[
                const SizedBox(height: 16),
                Text(
                  said,
                  key: const Key('unlock-said'),
                  textAlign: TextAlign.center,
                  style: theme.textTheme.bodyMedium?.copyWith(
                    color: said.startsWith('Not') || said.startsWith('Could')
                        ? look.danger
                        : look.text,
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}
