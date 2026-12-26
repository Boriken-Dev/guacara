import 'dart:async';

import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import '../settings.dart';
import 'core/core.dart';
import 'dialogs.dart';
import 'vault.dart';

/// The link the browser extension reaches the app over: on while the settings say so, asked again and again for what
/// waits for the person.
class BrowserLink extends ChangeNotifier {
  BrowserLink(this._core, this._settings, {this._notices}) {
    _settings.addListener(_follow);
    unawaited(_begin());
  }

  /// How often the library is asked while the link is on. A person waits for the dialog this brings.
  static const every = Duration(milliseconds: 500);

  static const _questionNotice = 'browser-question';
  static const _showNotice = 'browser-show';

  final Core _core;
  final Settings _settings;

  /// Shows what waits while no window of the app is looked at; null shows nothing.
  final NotifyWhenAway? _notices;

  Browsers? _now;
  String? _failed;
  bool? _wanted;
  Timer? _next;
  var _asking = false;
  var _over = false;

  /// The link as it stood when it was last asked; null before the first answer.
  Browsers? get now => _now;

  /// Why the link does not serve although the settings say it should.
  String? get problem => _failed ?? _now?.why;

  /// What waits for the person.
  BrowsersQuestion? get question => _now?.question;

  Future<void> _begin() async {
    if (_settings.browsers) {
      _follow();
    } else {
      _wanted = false;
      await _take(_core.browsers);
    }
  }

  void _follow() {
    final on = _settings.browsers;
    if (on == _wanted) return;
    _wanted = on;
    unawaited(_take(() => _core.serveBrowsers(on)));
  }

  /// Gives the person's answer to [question], one that may no longer wait.
  Future<void> answer(BrowsersQuestion question, bool yes) =>
      _take(() => _core.answerBrowser(question.id, yes));

  /// Forgets a paired browser: it is refused from now on.
  Future<void> forget(String peer) => _take(() => _core.forgetBrowser(peer));

  Future<void> _take(Future<Browsers> Function() ask) async {
    Browsers? now;
    String? failed;
    try {
      now = await ask();
    } on CoreFailure catch (failure) {
      failed = failure.message;
    }
    if (_over) return;
    final before = _now;
    final changed = failed != _failed || (now != null && now != before);
    _failed = failed;
    if (now != null) {
      _now = now;
      _tell(before, now);
    }
    if (changed) notifyListeners();
    _next?.cancel();
    _next = _wanted == true ? Timer(every, _poll) : null;
  }

  Future<void> _poll() async {
    if (_asking) return;
    _asking = true;
    try {
      await _take(_core.browsers);
    } finally {
      _asking = false;
    }
  }

  void _tell(Browsers? before, Browsers now) {
    final notices = _notices;
    if (notices == null || before == null) return;
    if (now.question case final question?
        when question.id != before.question?.id) {
      unawaited(
        notices.show(
          AppNotice(
            id: _questionNotice,
            title: question.kind == BrowsersQuestionKind.pair
                ? 'A browser asks to be paired'
                : 'A browser asks for a login',
            body: 'Open Guácara to answer.',
          ),
        ),
      );
    } else if (now.shows > before.shows) {
      unawaited(
        notices.show(
          const AppNotice(
            id: _showNotice,
            title: 'Open Guácara',
            body:
                'The browser asks for the app. Unlock a vault to fill from it.',
          ),
        ),
      );
    }
  }

  @override
  void dispose() {
    _over = true;
    _next?.cancel();
    _settings.removeListener(_follow);
    super.dispose();
  }
}

/// Puts a dialog over [child] while a browser's question waits, and takes it away when it no longer does.
class BrowserQuestions extends StatefulWidget {
  const BrowserQuestions({
    super.key,
    required this.link,
    required this.vault,
    required this.child,
  });

  final BrowserLink link;
  final Vault vault;
  final Widget child;

  @override
  State<BrowserQuestions> createState() => _BrowserQuestionsState();
}

class _BrowserQuestionsState extends State<BrowserQuestions> {
  /// The question whose dialog is open, or was answered here last.
  int? _shown;

  @override
  void initState() {
    super.initState();
    widget.link.addListener(_look);
    WidgetsBinding.instance.addPostFrameCallback((_) => _look());
  }

  @override
  void dispose() {
    widget.link.removeListener(_look);
    super.dispose();
  }

  Future<void> _look() async {
    final question = widget.link.question;
    if (!mounted || question == null || question.id == _shown) return;
    _shown = question.id;
    final yes = await showVaultDialog<bool>(
      context,
      widget.vault,
      label: 'A browser asks',
      builder: (context) => _QuestionDialog(question, widget.link),
    );
    // No answer from the person and the question gone: there is nothing to answer.
    if (widget.link.question?.id == question.id) {
      await widget.link.answer(question, yes ?? false);
    }
    _look();
  }

  @override
  Widget build(BuildContext context) => widget.child;
}

class _QuestionDialog extends StatefulWidget {
  const _QuestionDialog(this.question, this.link);

  final BrowsersQuestion question;
  final BrowserLink link;

  @override
  State<_QuestionDialog> createState() => _QuestionDialogState();
}

class _QuestionDialogState extends State<_QuestionDialog> {
  @override
  void initState() {
    super.initState();
    widget.link.addListener(_look);
  }

  @override
  void dispose() {
    widget.link.removeListener(_look);
    super.dispose();
  }

  /// Closes the dialog once its question no longer waits: it ran out of time, or the browser went.
  void _look() {
    if (widget.link.question?.id == widget.question.id) return;
    widget.link.removeListener(_look);
    if (ModalRoute.of(context) case final route? when route.isActive) {
      Navigator.of(context).removeRoute(route);
    }
  }

  @override
  Widget build(BuildContext context) {
    final question = widget.question;
    final (title, body, yes, no) = switch (question.kind) {
      BrowsersQuestionKind.pair => (
        'Pair this browser?',
        _PairBody(question),
        'Pair',
        'Do not pair',
      ),
      BrowsersQuestionKind.fill => (
        'Fill this login?',
        _FillBody(question),
        'Fill it',
        'Do not fill',
      ),
      BrowsersQuestionKind.unknown => (
        'A browser asks for something this version does not know',
        const Text('Update Guácara to answer it.'),
        null,
        'Refuse',
      ),
    };
    return ShellDialog(
      title: title,
      leading: const Icon(Icons.language),
      body: body,
      actions: [
        // The dialog comes by itself: Enter pressed for something else must refuse.
        TextButton(
          autofocus: true,
          onPressed: () => Navigator.of(context).pop(false),
          child: Text(no),
        ),
        if (yes != null)
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(yes),
          ),
      ],
    );
  }
}

class _PairBody extends StatelessWidget {
  const _PairBody(this.question);

  final BrowsersQuestion question;

  @override
  Widget build(BuildContext context) {
    final look = LookTokens.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text('It calls itself “${question.browser}”.'),
        const SizedBox(height: 16),
        Center(
          child: Text(
            question.code ?? '',
            style: Theme.of(context).textTheme.displaySmall?.copyWith(
              fontFeatures: const [FontFeature.tabularFigures()],
              letterSpacing: 2,
            ),
          ),
        ),
        const SizedBox(height: 16),
        const Text(
          'Pair it only if you started this in the browser and the extension shows the same code.',
        ),
        const SizedBox(height: 8),
        Text(
          'A paired browser may ask which logins match the site in front of you, and for the one you choose. You can '
          'remove it in the settings.',
          style: TextStyle(color: look.muted),
        ),
      ],
    );
  }
}

class _FillBody extends StatelessWidget {
  const _FillBody(this.question);

  final BrowsersQuestion question;

  @override
  Widget build(BuildContext context) {
    final look = LookTokens.of(context);
    final hosts = question.savedFor ?? const <String>[];
    final exposed = question.exposed ?? false;
    final related = question.related ?? false;
    final warnings = [
      if (!related)
        'This login is not saved for this page. A page that looks like another one is how passwords are stolen.'
      else if (!exposed)
        'The page is another address of the site this login is saved for.',
      if (exposed) 'The page is not encrypted (http): anyone on the way can read what is filled in.',
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        _Fact('Page', question.site ?? ''),
        _Fact('Login', '${question.title} (${question.vault})'),
        _Fact('Saved for', hosts.isEmpty ? 'no site' : hosts.join(', ')),
        _Fact('Asked by', question.browser),
        const SizedBox(height: 12),
        for (final warning in warnings)
          Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                ExcludeSemantics(
                  child: Icon(
                    Icons.warning_amber,
                    size: 20,
                    color: look.danger,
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
}

class _Fact extends StatelessWidget {
  const _Fact(this.name, this.value);

  final String name;
  final String value;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(bottom: 6),
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SizedBox(
          width: 88,
          child: Text(
            name,
            style: TextStyle(color: LookTokens.of(context).muted),
          ),
        ),
        Expanded(child: Text(value)),
      ],
    ),
  );
}

/// The settings page's part about browsers: the switch, and the paired browsers.
class BrowserSettings extends StatelessWidget {
  const BrowserSettings({
    super.key,
    required this.settings,
    required this.link,
  });

  final Settings settings;
  final BrowserLink link;

  static String _day(BigInt seconds) {
    final at = DateTime.fromMillisecondsSinceEpoch(seconds.toInt() * 1000);
    return '${at.year}-${'${at.month}'.padLeft(2, '0')}-${'${at.day}'.padLeft(2, '0')}';
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: Listenable.merge([settings, link]),
    builder: (context, _) {
      final paired = link.now?.paired ?? const [];
      return SettingsGroup(
        title: 'Browser extension',
        children: [
          SettingsSwitch(
            title: 'Fill logins in a browser',
            description:
                'A browser you pair may ask which logins match the site in front of you, and for the one you choose. '
                'It never gets the vault, and gets nothing from one that is locked.',
            value: settings.browsers,
            onChanged: (on) => settings.browsers = on,
          ),
          if (link.problem case final problem?)
            SettingsRow(
              title: 'The browser link has a problem',
              content: Text(
                problem,
                style: TextStyle(color: LookTokens.of(context).danger),
              ),
            ),
          for (final each in paired)
            SettingsRow(
              key: ValueKey('paired ${each.peer}'),
              title: each.name,
              description: switch (each.pairedAt) {
                final at? => 'Paired ${_day(at)}',
                null => 'Paired',
              },
              control: TextButton(
                onPressed: () => link.forget(each.peer),
                child: Text(
                  'Remove',
                  semanticsLabel: 'Remove the browser ${each.name}',
                ),
              ),
            ),
          if (paired.isEmpty)
            const SettingsRow(
              title: 'No browser is paired',
              description:
                  'Run “guacara native install” once so that the browsers find Guácara, then choose Pair in the '
                  'extension.',
            ),
        ],
      );
    },
  );
}
