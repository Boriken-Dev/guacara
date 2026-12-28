import 'dart:async';

import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

/// Whether the app starts as the person signs in: asked of the system each time it is shown, and never on before they
/// say so.
class LoginSetting extends StatefulWidget {
  const LoginSetting(this.login, {super.key});

  final LoginStart login;

  @override
  State<LoginSetting> createState() => _LoginSettingState();
}

class _LoginSettingState extends State<LoginSetting> {
  LoginStartState? _now;
  var _refused = false;

  /// The person may have been in the system's own settings meanwhile.
  late final _back = AppLifecycleListener(onResume: _ask);

  @override
  void initState() {
    super.initState();
    _back;
    unawaited(_ask());
  }

  @override
  void dispose() {
    _back.dispose();
    super.dispose();
  }

  Future<void> _ask() async {
    final now = await widget.login.state();
    if (mounted) setState(() => _now = now);
  }

  Future<void> _set(bool on) async {
    final now = await widget.login.set(on);
    if (!mounted) return;
    setState(() {
      _now = now;
      _refused = (now == LoginStartState.on) != on;
    });
  }

  @override
  Widget build(BuildContext context) => SettingsSwitch(
    title: 'Start Guácara when I sign in',
    description: switch (_now) {
      LoginStartState.offByPerson =>
        'It is turned off in the system’s own settings, among the apps that start with it, and is turned on again only '
            'there.',
      LoginStartState.notHere => 'This system does not let Guácara do it.',
      _ when _refused => 'The system did not take the change.',
      LoginStartState.another =>
        'Another copy of Guácara starts now. Turned on, it is this one.',
      _ => 'It starts with no window, beside its icon in the tray, and unlocks no vault.',
    },
    value: _now == LoginStartState.on,
    onChanged: switch (_now) {
      null || LoginStartState.offByPerson || LoginStartState.notHere => null,
      _ => (on) => unawaited(_set(on)),
    },
  );
}
