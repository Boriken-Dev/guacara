import 'package:caney/caney.dart';
import 'package:caney_forms/caney_forms.dart';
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

/// Opens the form [builder] answers as [showVaultDialog] opens a dialog; true once it has saved.
Future<bool?> showVaultForm(
  BuildContext context,
  Vault vault, {
  required String title,
  required WidgetBuilder builder,
  double maxWidth = 560,
}) {
  vault.conceal();
  return showCaneyFormDialog(
    context,
    title: title,
    builder: builder,
    maxWidth: maxWidth,
  );
}

/// Asks before something is removed, the keys on keeping it. What was revealed is hidden, as by any dialog here.
Future<bool> confirmVaultRemoval(
  BuildContext context,
  Vault vault, {
  required String title,
  required String body,
  String action = 'Remove',
}) {
  vault.conceal();
  return confirmRemoval(context, title: title, body: body, action: action);
}

/// For a dialog with a form: a press beside it leaves it open, since what was typed would be lost.
bool notFromOutside(ShellDismissal cause) => cause != ShellDismissal.outside;

/// A [ChangeNotifier] that tells its listeners something happened.
class Signal extends ChangeNotifier {
  void fire() => notifyListeners();
}
