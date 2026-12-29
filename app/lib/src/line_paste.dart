import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

final _lastEnds = RegExp(r'[\r\n]+$');

/// Whether [text] has a line break other than at its end, where copying a password from a terminal leaves one.
bool hasLines(String text) =>
    text.replaceFirst(_lastEnds, '').contains(RegExp(r'[\r\n]'));

/// Around a field of one line, from which Flutter takes every line break: a paste of several lines goes to [onLines] with
/// the whole value it makes, and any other is pasted as always.
class LinePaste extends StatelessWidget {
  const LinePaste({super.key, required this.onLines, required this.child});

  final ValueChanged<TextEditingValue> onLines;
  final Widget child;

  @override
  Widget build(BuildContext context) =>
      Actions(actions: {PasteTextIntent: _PasteLines(onLines)}, child: child);
}

class _PasteLines extends ContextAction<PasteTextIntent> {
  _PasteLines(this.onLines);

  final ValueChanged<TextEditingValue> onLines;

  @override
  void invoke(PasteTextIntent intent, [BuildContext? context]) {
    final field = context?.findAncestorStateOfType<EditableTextState>();
    if (field == null || field.widget.readOnly) return;
    unawaited(_paste(field, intent.cause));
  }

  Future<void> _paste(
    EditableTextState field,
    SelectionChangedCause cause,
  ) async {
    final text = (await Clipboard.getData(Clipboard.kTextPlain))?.text;
    if (!field.mounted) return;
    if (text == null || !hasLines(text)) return field.pasteText(cause);
    final before = field.textEditingValue;
    final at = before.selection.isValid
        ? before.selection
        : TextSelection.collapsed(offset: before.text.length);
    final lines = text.replaceAll('\r\n', '\n').replaceAll('\r', '\n');
    onLines(before.replaced(at, lines));
  }
}
