import 'dart:async';

import 'package:caney/caney.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'brand.dart';
import 'core/core.dart';
import 'secret_copy.dart';
import 'vault.dart';

/// How long the window waits between two questions to a vault that the system is unlocking.
const pollEvery = Duration(seconds: 1);

/// The action a vault whose store is not made yet offers: making it (a sealed file, with its first password).
const setUpAction = 'set_up';

/// Unlocks a locked vault, drawn in place of its items: a password where it takes one, the form a provider asked
/// for, a button that asks the system to show its own window, or, for a store not made yet, the form that makes it.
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

  /// The password just sent was refused: said under the password field, not apart from it.
  var _wrong = false;
  var _reveal = false;
  var _busy = false;
  Timer? _poll;

  InstanceRow get row => widget.row;

  /// The form that makes the store, when the vault offers to.
  FormModel? _create;

  @override
  void initState() {
    super.initState();
    if (row.pending == true) {
      _said = 'The last try asked for more. Unlock again to start over.';
    }
    final setUp = (row.actions ?? const <InstanceRowActionsItem>[])
        .where((action) => action.name == setUpAction && action.form is Map)
        .firstOrNull;
    if (setUp != null) {
      _create = FormModel(
        schema: Map<String, Object?>.from(setUp.form! as Map),
      );
    }
  }

  Future<void> _makeStore() async {
    final form = _create;
    if (form == null || _busy) return;
    if (form.check().isNotEmpty) {
      setState(() => _said = 'Fill in what the form asks for.');
      return;
    }
    setState(() {
      _busy = true;
      _said = null;
    });
    final Acted answer;
    final InstanceRow now;
    try {
      answer = await widget.vault.core.act(
        row.name,
        Acting(action: setUpAction, input: form.value()),
      );
      now = await widget.vault.core.state(row.name);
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
    if (!answer.done) {
      setState(() => _said = 'Not made: ${answer.why ?? answer.outcome.name}.');
      return;
    }
    await widget.vault.unlocked(now);
  }

  @override
  void dispose() {
    _poll?.cancel();
    _password
      ..clear()
      ..dispose();
    _focus.dispose();
    _form?.dispose();
    _create?.dispose();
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
      _wrong = false;
      _reveal = false;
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
            ? FormModel(schema: Map<String, Object?>.from(schema))
            : null;
        setState(
          () =>
              _said = answer.why ?? 'One more step: fill in what it asks for.',
        );
      case Outcome.refused:
        if (_form == null && row.takesSecret == true) {
          setState(() => _wrong = true);
        } else {
          setState(
            () =>
                _said = 'Not unlocked: ${answer.why ?? 'it was not accepted.'}',
          );
        }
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
    final create = _create;
    final waiting = _poll?.isActive ?? false;
    return CaveBackdrop(
      child: Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 380),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                const Center(child: GuacaraMark(size: 80)),
                const SizedBox(height: 12),
                Text(
                  create != null
                      ? '${row.name} is not made yet'
                      : '${row.name} is locked',
                  textAlign: TextAlign.center,
                  style: theme.textTheme.titleLarge,
                ),
                const SizedBox(height: 4),
                Text(
                  row.title ?? row.providerName,
                  textAlign: TextAlign.center,
                  style: theme.textTheme.bodyMedium?.copyWith(
                    color: look.muted,
                  ),
                ),
                const SizedBox(height: 24),
                if (create != null) ...[
                  Text(
                    'Choose the password that will open it. It is kept nowhere else: without it, what is '
                    'in this vault cannot be read.',
                    textAlign: TextAlign.center,
                    style: theme.textTheme.bodyMedium,
                  ),
                  const SizedBox(height: 16),
                  SecretCopies.ofForm(
                    child: IntakeFormView(
                      model: create,
                      onSubmitted: (_) => _makeStore(),
                    ),
                  ),
                  const SizedBox(height: 16),
                  FilledButton(
                    key: const Key('create-store'),
                    onPressed: _busy ? null : _makeStore,
                    child: const Text('Create'),
                  ),
                ] else if (form != null) ...[
                  SecretCopies.ofForm(
                    child: IntakeFormView(
                      model: form,
                      onSubmitted: (_) => _unlock(),
                    ),
                  ),
                  const SizedBox(height: 16),
                  FilledButton(
                    onPressed: _busy ? null : _unlock,
                    child: const Text('Continue'),
                  ),
                ] else if (row.takesSecret == true) ...[
                  SecretCopies(
                    child: TextField(
                      key: const Key('unlock-password'),
                      contextMenuBuilder: secretMenu,
                      controller: _password,
                      focusNode: _focus,
                      autofocus: true,
                      obscureText: !_reveal,
                      enableSuggestions: false,
                      autocorrect: false,
                      // Read-only rather than disabled while a try runs: a disabled field drops its focus,
                      // and a refused password should leave the cursor in the field.
                      readOnly: _busy,
                      onSubmitted: (_) => _unlock(),
                      onChanged: (_) {
                        if (_wrong) setState(() => _wrong = false);
                      },
                      decoration: InputDecoration(
                        labelText: 'Password',
                        errorText: _wrong
                            ? 'That password is not right.'
                            : null,
                        border: const OutlineInputBorder(),
                        suffixIcon: IconButton(
                          tooltip: _reveal
                              ? 'Hide what is typed'
                              : 'Show what is typed',
                          icon: Icon(
                            _reveal
                                ? Icons.visibility_off_outlined
                                : Icons.visibility_outlined,
                            size: 18,
                          ),
                          onPressed: () {
                            setState(() => _reveal = !_reveal);
                            _focus.requestFocus();
                          },
                        ),
                      ),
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
      ),
    );
  }
}
