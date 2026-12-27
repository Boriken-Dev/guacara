import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

final _breaks = RegExp(r'[\s\u0000-\u001f\u007f-\u009f\u2028\u2029]+');

/// Marks that show nothing and turn or join what is around them.
final _marks = RegExp(
  r'[\u00ad\u061c\u180e\u200b\u200e\u200f\u202a-\u202e\u2060-\u206f\ufeff]',
);

/// [text], which somebody else may have written, as one line that cannot pass for more: no line break, nothing that
/// turns the direction of what stands beside it, and no more than [most] characters.
String oneLine(String text, {int most = 160}) {
  // Cut first: what is looked at stays small whatever was written.
  final runes = text.runes;
  final start = runes.length > most * 4 ? runes.take(most * 4) : runes;
  final clean = String.fromCharCodes(start)
      .replaceAll(_marks, '')
      .replaceAll(_breaks, ' ')
      .trim();
  if (clean.runes.length <= most && start.length == runes.length) return clean;
  return '${String.fromCharCodes(clean.runes.take(most))}…';
}

/// The end of a page's address or of a file's path: the part that says what it is comes last, so a long one loses its
/// start.
String endOf(String site, {int most = 120}) {
  final clean = site.replaceAll(_marks, '').replaceAll(_breaks, ' ').trim();
  final runes = clean.runes;
  return runes.length <= most
      ? clean
      : '…${String.fromCharCodes(runes.skip(runes.length - most))}';
}

/// A name in the app's words, and beside it lines of text that may be somebody else's: each on one line, cut with an
/// ellipsis.
class Fact extends StatelessWidget {
  const Fact(this.name, this.lines, {super.key, this.note, this.whole = false});

  final String name;
  final List<String> lines;

  /// The app's own words under the lines.
  final String? note;

  /// Shows the text over more lines rather than cut: for one the app has already kept short.
  final bool whole;

  @override
  Widget build(BuildContext context) {
    final muted = TextStyle(color: LookTokens.of(context).muted);
    return Padding(
      padding: const EdgeInsets.only(bottom: 6),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(width: 88, child: Text(name, style: muted)),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                for (final line in lines)
                  Text(
                    line,
                    maxLines: whole ? null : 1,
                    overflow: whole ? null : TextOverflow.ellipsis,
                    softWrap: whole,
                  ),
                if (note case final note?) Text(note, style: muted),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// What a person must see before anything else in a dialog.
class Warnings extends StatelessWidget {
  const Warnings(this.all, {super.key});

  final List<String> all;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    mainAxisSize: MainAxisSize.min,
    children: [
      for (final warning in all)
        Padding(
          padding: const EdgeInsets.only(bottom: 12),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              ExcludeSemantics(
                child: Icon(
                  Icons.warning_amber,
                  size: 20,
                  color: LookTokens.of(context).danger,
                ),
              ),
              const SizedBox(width: 8),
              Expanded(child: Text(warning)),
            ],
          ),
        ),
    ],
  );
}

/// The two ways out of a question, the prominent one last. Enter always refuses; with a warning on screen refusing is
/// the prominent one too, so that saying yes to it takes a look.
List<Widget> choices({
  required bool warned,
  required String no,
  required VoidCallback onNo,
  String? yes,
  VoidCallback? onYes,
}) {
  final accept = yes == null
      ? null
      : warned
      ? TextButton(onPressed: onYes, child: Text(yes))
      : FilledButton(onPressed: onYes, child: Text(yes));
  return warned || accept == null
      ? [
          ?accept,
          FilledButton(autofocus: true, onPressed: onNo, child: Text(no)),
        ]
      : [TextButton(autofocus: true, onPressed: onNo, child: Text(no)), accept];
}
