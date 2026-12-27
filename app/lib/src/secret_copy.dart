import 'dart:async';

import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

/// How long a copied secret stays on the clipboard.
const clearedAfter = Duration(seconds: 30);

/// What a copy of a secret tells the person.
final copiedWords =
    'Copied, marked private: the clipboard history skips it. It is cleared in ${clearedAfter.inSeconds} seconds.';

/// The same, where the system does not let the app clear it for certain.
const copiedToStay =
    'Copied, marked private. It may stay on the clipboard until something else is copied.';

/// What is said of a copy, and how.
(String, NoticeKind) saidOf(SecretCopyAnswer answer) => switch (answer) {
  SecretCopied(clearing: SecretClearing.onTime) => (
    copiedWords,
    NoticeKind.success,
  ),
  SecretCopied() => (copiedToStay, NoticeKind.warning),
  SecretNotGiven() => ('Not copied.', NoticeKind.warning),
  SecretFetchFailed() => (
    'Not copied: it could not be read.',
    NoticeKind.error,
  ),
  SecretCopyRefused() => (
    'Not copied: the clipboard was busy, or something else was copied meanwhile.',
    NoticeKind.warning,
  ),
};

/// Around a field or a selectable text that shows a secret: what the keys copy or cut of it is marked private and
/// cleared, as with the button. The field takes [secretMenu] as its `contextMenuBuilder`, since a menu's entries do not
/// come through here.
class SecretCopies extends StatelessWidget {
  const SecretCopies({super.key, this.isSecret = true, required this.child})
    : _allOfIt = true;

  /// Around a form: only a field from which the keyboard is to learn nothing holds a secret.
  const SecretCopies.ofForm({super.key, required this.child})
    : isSecret = true,
      _allOfIt = false;

  /// False copies as any text is copied.
  final bool isSecret;
  final Widget child;
  final bool _allOfIt;

  @override
  Widget build(BuildContext context) => Actions(
    actions: {if (isSecret) CopySelectionTextIntent: _CopySecret(_allOfIt)},
    child: child,
  );
}

class _CopySecret extends ContextAction<CopySelectionTextIntent> {
  _CopySecret(this.allOfIt);

  final bool allOfIt;

  @override
  void invoke(CopySelectionTextIntent intent, [BuildContext? context]) {
    final field = context?.findAncestorStateOfType<EditableTextState>();
    if (field == null) return;
    if (!allOfIt && field.widget.enableSuggestions) {
      callingAction?.invoke(intent);
      return;
    }
    unawaited(_copy(field, cut: intent.collapseSelection));
  }
}

/// The menu of a field that shows no secret: Flutter's own.
Widget plainMenu(BuildContext context, EditableTextState field) =>
    AdaptiveTextSelectionToolbar.editableText(editableTextState: field);

/// The menu of a field that shows a secret: copying and cutting as in [SecretCopies], pasting and selecting, and nothing
/// that hands the text to another program.
Widget secretMenu(BuildContext context, EditableTextState field) {
  VoidCallback copy({required bool cut}) => () {
    field.hideToolbar();
    unawaited(_copy(field, cut: cut));
  };
  return AdaptiveTextSelectionToolbar.buttonItems(
    anchors: field.contextMenuAnchors,
    buttonItems: [
      for (final entry in field.contextMenuButtonItems)
        switch (entry.type) {
          ContextMenuButtonType.copy => entry.copyWith(
            onPressed: copy(cut: false),
          ),
          ContextMenuButtonType.cut => entry.copyWith(
            onPressed: copy(cut: true),
          ),
          ContextMenuButtonType.paste ||
          ContextMenuButtonType.selectAll => entry,
          _ => null,
        },
    ].nonNulls.toList(),
  );
}

/// Copies what is selected in [field]; a cut takes it out once it is on the clipboard.
Future<void> _copy(EditableTextState field, {required bool cut}) async {
  final before = field.textEditingValue;
  final chosen = before.selection;
  // Dots are not copied: what is hidden is not to be had by selecting it.
  if (field.widget.obscureText || !chosen.isValid || chosen.isCollapsed) {
    return;
  }
  final text = chosen.textInside(before.text);
  final answer = await copySecret(
    field.context,
    () async => text,
    clearAfter: clearedAfter,
  );
  if (!field.mounted) return;
  if (cut &&
      answer is SecretCopied &&
      !field.widget.readOnly &&
      field.textEditingValue == before) {
    field.userUpdateTextEditingValue(
      before.replaced(chosen, ''),
      SelectionChangedCause.keyboard,
    );
  }
  final (said, kind) = saidOf(answer);
  ShellNotices.maybeOf(field.context)?.show(said, kind: kind);
}
