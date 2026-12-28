import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'vault.dart';

/// Opens a dialog over the window. Every dialog of the app opens through here: a revealed value is hidden again as
/// one opens, so that nothing secret stays readable behind or beside it.
Future<T?> showVaultDialog<T>(
  BuildContext context,
  Vault vault, {
  required WidgetBuilder builder,
  double maxWidth = 560,
  String? label,
  bool Function(ShellDismissal cause)? dismissible,
}) {
  vault.conceal();
  return showShellDialog<T>(
    context,
    builder: builder,
    maxWidth: maxWidth,
    label: label,
    dismissible: dismissible,
  );
}

/// For a dialog with a form: a press beside it leaves it open, since what was typed would be lost.
bool notFromOutside(ShellDismissal cause) => cause != ShellDismissal.outside;

/// A [ChangeNotifier] that tells its listeners something happened.
class Signal extends ChangeNotifier {
  void fire() => notifyListeners();
}
