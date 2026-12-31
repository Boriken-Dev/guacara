import 'dart:async';

import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'access.dart';
import 'core/core.dart';
import 'machines.dart' show CertificateField, showsCertificate;
import 'plain_text.dart';
import 'sharing.dart';

/// Pairs this machine with another: one of the two shows a PIN, which is typed on the other. Answers the name of the
/// machine paired. The PIN is held only while this dialog is open.
class PairingDialog extends StatefulWidget {
  const PairingDialog({super.key, required this.core, required this.sharing});

  final Core core;
  final SharingLink sharing;

  /// How often the library is asked how the pairing goes.
  static const every = Duration(milliseconds: 500);

  /// How often what the local network says is looked at.
  static const finds = Duration(seconds: 1);

  @override
  State<PairingDialog> createState() => _PairingDialogState();
}

class _PairingDialogState extends State<PairingDialog> {
  final _name = TextEditingController();
  final _to = TextEditingController();
  final _pin = TextEditingController();
  final _certificate = TextEditingController();

  /// Whether the PIN is shown here, or typed here.
  var _shows = true;

  /// What the other machine may do here, and whether each use is asked about.
  var _access = MachineAccess.none;
  var _asks = true;

  Pairing? _now;
  String? _failed;
  Timer? _next;

  /// What the local network says, while the person has it looked at; null before.
  Nearby? _near;
  Timer? _look;

  bool get _runs => switch (_now?.step) {
    PairingStep.working || PairingStep.shown => true,
    _ => false,
  };

  @override
  void dispose() {
    _next?.cancel();
    _stopLooking();
    // Whatever way the dialog closed, no PIN stays good behind it.
    if (_runs) {
      unawaited(widget.core.stopPairing().then((_) {}, onError: (_) {}));
    }
    _name.dispose();
    _to.dispose();
    _pin.dispose();
    _certificate.dispose();
    super.dispose();
  }

  Future<void> _take(Future<Pairing> Function() ask) async {
    Pairing? now;
    String? failed;
    try {
      now = await ask();
    } on CoreFailure catch (failure) {
      failed = failure.message;
    }
    if (!mounted) return;
    setState(() {
      _now = now;
      _failed = failed;
    });
    _next?.cancel();
    if (_runs) {
      _next = Timer(PairingDialog.every, () => _take(widget.core.pairing));
    }
  }

  void _begin() {
    if (_missing != null) return;
    final pin = _pin.text.trim();
    _pin.clear();
    unawaited(
      _take(
        () => widget.core.pairMachine(
          PairingRequest(
            name: _name.text.trim(),
            to: _shows ? null : _to.text.trim(),
            certificate: _shows || !showsCertificate(_to.text)
                ? null
                : _certificate.text.trim(),
            pin: _shows ? null : pin,
            access: PairingRequestAccess.values.byName(_access.name),
            ask: _asks,
          ),
        ),
      ),
    );
  }

  void _stopLooking() {
    _look?.cancel();
    if (_near == null) return;
    _near = null;
    unawaited(widget.core.near(false).then((_) {}, onError: (_) {}));
  }

  /// Hears who says on this network that they share vaults, again and again. Only once the person asks for it: the system
  /// may ask whether Guácara may listen.
  Future<void> _find() async {
    if (_near == null) setState(() => _near = const Nearby(machines: []));
    Nearby near;
    try {
      near = await widget.core.near(true);
    } on CoreFailure catch (failure) {
      near = Nearby(machines: const [], why: failure.message);
    }
    if (!mounted || _near == null) return;
    setState(() => _near = near);
    _look = near.why == null ? Timer(PairingDialog.finds, _find) : null;
  }

  Widget _found(BuildContext context, bool works) {
    final look = LookTokens.of(context);
    final near = _near;
    if (near == null || near.why != null) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          TextButton.icon(
            onPressed: works ? null : _find,
            icon: const Icon(Icons.wifi_find_outlined, size: 18),
            label: const Text('Find it on this network'),
          ),
          if (near?.why case final why?)
            Text(oneLine(why), style: TextStyle(color: look.danger)),
        ],
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (near.machines.isNotEmpty)
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              for (final each in near.machines)
                ChoiceChip(
                  key: Key('near-${each.address}'),
                  avatar: const Icon(Icons.devices_outlined, size: 16),
                  label: Text(
                    '${oneLine(each.name, most: 40)} at ${oneLine(each.address, most: 60)}',
                  ),
                  showCheckmark: false,
                  selected: _to.text.trim() == each.address,
                  onSelected: works ? null : (_) => _to.text = each.address,
                ),
            ],
          ),
        const SizedBox(height: 8),
        Text(
          near.machines.isEmpty
              ? 'Looking. The other machine is found when “Tell this network that it is here” is on there.'
              : 'Anybody on this network can call themselves so. The PIN is what proves it is yours.',
          style: Theme.of(context).textTheme.bodySmall
              ?.copyWith(color: look.muted),
        ),
      ],
    );
  }

  /// What is still to be filled in; null when the pairing can begin.
  String? get _missing => _name.text.trim().isEmpty
      ? 'Give the other machine a name.'
      : _shows || (_to.text.trim().isNotEmpty && _pin.text.trim().isNotEmpty)
      ? null
      : 'Type the address and the PIN the other machine shows.';

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: Listenable.merge([widget.sharing, _name, _to, _pin]),
    builder: (context, _) => switch (_now?.step) {
      PairingStep.shown => _shown(context, _now!),
      PairingStep.done => _done(_now!),
      _ => _ask(context),
    },
  );

  Widget _ask(BuildContext context) {
    final look = LookTokens.of(context);
    final served = widget.sharing.now?.machines;
    final listens = served?.at != null;
    final works = _now?.step == PairingStep.working;
    final why = _failed ?? _now?.why;
    return ShellDialog(
      title: 'Pair a machine',
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const Text(
            'Open Guácara on both machines, or the settings of its browser extension on one. One shows a PIN, and it is '
            'typed on the other: the extension only types it, and needs this machine to listen at a ws:// address.',
          ),
          const SizedBox(height: 16),
          SegmentedChoice<bool>(
            label: 'Where the PIN is shown',
            options: const [
              SegmentOption(value: true, label: 'Show a PIN here'),
              SegmentOption(value: false, label: 'Type a PIN here'),
            ],
            selected: _shows,
            onChanged: works
                ? null
                : (shows) => setState(() {
                    _shows = shows;
                    _now = null;
                    if (shows) _stopLooking();
                  }),
          ),
          const SizedBox(height: 16),
          TextField(
            key: const Key('pairing-name'),
            controller: _name,
            autofocus: true,
            enabled: !works,
            autocorrect: false,
            decoration: const InputDecoration(
              labelText: 'What you call the other machine',
              helperText: 'Letters, digits, - and _',
              border: OutlineInputBorder(),
            ),
          ),
          const SizedBox(height: 16),
          if (_shows && !listens)
            Text(
              'To show a PIN here, turn on “Let paired machines in” first. A PIN the other machine shows can be typed '
              'here without it.',
              style: TextStyle(color: look.danger),
            ),
          if (!_shows) ...[
            _found(context, works),
            const SizedBox(height: 8),
            TextField(
              key: const Key('pairing-address'),
              controller: _to,
              enabled: !works,
              autocorrect: false,
              decoration: const InputDecoration(
                labelText: 'Address and port of the other machine',
                helperText: 'Such as 192.168.1.20:7722',
                border: OutlineInputBorder(),
              ),
            ),
            CertificateField(
              address: _to,
              certificate: _certificate,
              enabled: !works,
            ),
            const SizedBox(height: 16),
            TextField(
              key: const Key('pairing-pin'),
              controller: _pin,
              enabled: !works,
              autocorrect: false,
              enableSuggestions: false,
              onSubmitted: (_) => _begin(),
              decoration: const InputDecoration(
                labelText: 'PIN it shows',
                border: OutlineInputBorder(),
              ),
            ),
          ],
          const SizedBox(height: 16),
          Text(
            'What it may do on this computer',
            style: Theme.of(context).textTheme.titleSmall,
          ),
          const SizedBox(height: 8),
          AccessChoice(
            selected: _access,
            onChanged: works
                ? null
                : (access) => setState(() => _access = access),
          ),
          ExpansionTile(
            tilePadding: EdgeInsets.zero,
            title: const Text('Advanced'),
            expandedCrossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              SettingsSwitch(
                title: 'Ask me each time',
                description: _asks
                    ? 'Each value it reads, each change and each sign-in waits for your answer here.'
                    : 'It does what you chose unseen, whenever a vault is open.',
                value: _asks,
                onChanged: works
                    ? null
                    : (asks) => setState(() => _asks = asks),
              ),
              const Padding(
                padding: EdgeInsets.symmetric(vertical: 8),
                child: Text(
                  'Single keys, secrets and places to write are chosen on its page once it is paired.',
                ),
              ),
            ],
          ),
          if (works) ...[
            const SizedBox(height: 16),
            const LinearProgressIndicator(),
            const SizedBox(height: 8),
            Text(
              _shows ? 'Making a PIN' : 'Asking the other machine',
              style: TextStyle(color: look.muted),
            ),
          ] else if (why != null) ...[
            const SizedBox(height: 16),
            Text('Not paired: $why', style: TextStyle(color: look.danger)),
          ],
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: works || _missing != null || (_shows && !listens)
              ? null
              : _begin,
          child: Text(_shows ? 'Show a PIN' : 'Pair'),
        ),
      ],
    );
  }

  Widget _shown(BuildContext context, Pairing now) {
    final look = LookTokens.of(context);
    final at = widget.sharing.now?.machines.at;
    final port = at?.substring(at.lastIndexOf(':') + 1);
    final left = now.endsIn;
    return ShellDialog(
      title: 'Type this PIN on the other machine',
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const SizedBox(height: 8),
          if ((now.wrong ?? 0) > 0)
            const Warnings([
              'A wrong PIN came and spent the one shown before: this is another. If you did not type it, someone else reaches this machine.',
            ]),
          Center(
            // Typed on the other machine, never copied: a copy would stay in the clipboard's history.
            child: SelectionContainer.disabled(
              child: Text(
                now.pin ?? '',
                key: const Key('pin'),
                style: Theme.of(context).textTheme.displaySmall?.copyWith(
                  fontFeatures: const [FontFeature.tabularFigures()],
                  letterSpacing: 2,
                ),
              ),
            ),
          ),
          const SizedBox(height: 16),
          Text(
            port == null
                ? 'There, choose to type a PIN, and give this machine’s address.'
                : 'There, choose to type a PIN, and give this machine’s address with the port $port.',
          ),
          const SizedBox(height: 8),
          Text(
            [
              if (left != null) 'It ends in $left seconds.',
              'Paired machines wait until then.',
            ].join(' '),
            style: TextStyle(color: look.muted),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
      ],
    );
  }

  Widget _done(Pairing now) {
    final name = now.name ?? _name.text.trim();
    return ShellDialog(
      title: '$name is paired',
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text('What it may do here: ${accessWords(_access)}'),
          const SizedBox(height: 8),
          const Text(
            'You can change that on its page. What this computer may do there is chosen there.',
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Close'),
        ),
        FilledButton(
          autofocus: true,
          onPressed: () => Navigator.of(context).pop(name),
          child: const Text('Choose what it may use'),
        ),
      ],
    );
  }
}
