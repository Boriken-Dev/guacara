import 'package:caney/caney.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'secret_copy.dart';

/// A form that a provider asks a person to fill in, and what is wrong with it since they last tried to send it.
class AskedForm extends ChangeNotifier {
  AskedForm(Map<String, Object?> schema) : model = FormModel(schema: schema) {
    model.addListener(_changed);
  }

  final FormModel model;

  /// What to say under each field, by its path: found by [passes], gone at the next change.
  Map<String, String> get problems => _problems;
  Map<String, String> _problems = const {};

  /// Whether it can be sent as it is. Where not, the fields say why.
  bool passes() {
    _problems = model.check();
    notifyListeners();
    return _problems.isEmpty;
  }

  void _changed() {
    if (_problems.isEmpty) return;
    _problems = const {};
    notifyListeners();
  }

  @override
  void dispose() {
    model.dispose();
    super.dispose();
  }
}

/// Draws an [AskedForm], with what is wrong said where it is.
class AskedFormView extends StatelessWidget {
  const AskedFormView({super.key, required this.form, this.onSubmitted});

  final AskedForm form;

  /// The person pressed Enter in a field.
  final VoidCallback? onSubmitted;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: form,
    builder: (context, _) => IntakeFormView(
      model: form.model,
      problems: form.problems,
      copySecret: copyPrivately,
      onSubmitted: onSubmitted == null ? null : (_) => onSubmitted!(),
    ),
  );
}

/// The dialog of an [AskedForm]: closes with what was filled in, or with nothing when the person cancels.
class AskedFormDialog extends StatefulWidget {
  const AskedFormDialog({super.key, required this.title, required this.schema});

  /// The dialog's title, and the button that sends it.
  final String title;
  final Map<String, Object?> schema;

  @override
  State<AskedFormDialog> createState() => _AskedFormDialogState();
}

class _AskedFormDialogState extends State<AskedFormDialog> {
  // Held here, not by who asks: the dialog is drawn while it closes, after its answer is out.
  late final _form = AskedForm(widget.schema);

  @override
  void dispose() {
    _form.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ShellDialog(
    title: widget.title,
    body: AskedFormView(form: _form),
    actions: [
      TextButton(
        onPressed: () => Navigator.of(context).pop(),
        child: const Text('Cancel'),
      ),
      FilledButton(
        onPressed: () {
          if (_form.passes()) Navigator.of(context).pop(_form.model.value());
        },
        child: Text(widget.title),
      ),
    ],
  );
}
