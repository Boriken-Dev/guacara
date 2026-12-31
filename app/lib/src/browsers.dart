import 'dart:async';

import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import '../settings.dart';
import 'core/core.dart';

/// The link the browser extension reaches the app over: on while the settings say so, asked again and again for what
/// waits for the person.
class BrowserLink extends ChangeNotifier {
  BrowserLink(this._core, this._settings, {this._notices, this._raise}) {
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

  /// Brings the window to the front and says whether it is there. What a browser of this computer asks for, the person did
  /// a moment ago; nothing else brings the window over what they are at.
  final Future<bool> Function()? _raise;

  Browsers? _now;
  String? _failed;
  bool? _wanted;
  Timer? _next;
  var _asking = false;
  var _over = false;

  BrowserSetup? _setup;
  String? _setupFailed;

  /// Which program each browser starts for the extension; null before [readSetup] was answered.
  BrowserSetup? get setup => _setup;

  /// Why the browsers could not be told, or not be asked.
  String? get setupProblem => _setupFailed ?? _setup?.why;

  /// Looks at which program each browser starts.
  Future<void> readSetup() => _takeSetup(_core.browserSetup);

  /// Has the browsers start the command this app came with, or none.
  Future<void> setUp(bool on) => _takeSetup(() => _core.setUpBrowsers(on));

  Future<void> _takeSetup(Future<BrowserSetup> Function() ask) async {
    try {
      _setup = await ask();
      _setupFailed = null;
    } on CoreFailure catch (failure) {
      _setupFailed = failure.message;
    }
    if (!_over) notifyListeners();
  }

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

  /// Gives the person's choice of where to save.
  Future<void> answerSave(BrowsersQuestion question, int choice) =>
      _take(() => _core.answerBrowserSave(question.id, choice));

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
    if (before == null) return;
    if (now.question case final question?
        when question.id != before.question?.id) {
      unawaited(
        _call(
          AppNotice(
            id: _questionNotice,
            title: switch (question.kind) {
              BrowsersQuestionKind.pair => 'A browser asks to be paired',
              BrowsersQuestionKind.save => 'A browser asks to save a login',
              _ => 'A browser asks for a login',
            },
            body: 'Open Guácara to answer.',
          ),
        ),
      );
    } else if (now.shows > before.shows) {
      unawaited(
        _call(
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

  Future<void> _call(AppNotice notice) async {
    if (await _raise?.call() ?? false) return;
    if (!_over) await _notices?.show(notice);
  }

  @override
  void dispose() {
    _over = true;
    _next?.cancel();
    _settings.removeListener(_follow);
    super.dispose();
  }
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
            title: 'Fill and save logins in a browser',
            description:
                'A browser you pair may ask which logins match the site in front of you, for the one you choose, and to '
                'save one typed into a page. It never gets the vault, and gets nothing from one that is locked.',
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
          _Setup(link),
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
              description: 'Once the browsers can start Guácara, the extension shows this app in its settings: choose Pair there.',
            ),
        ],
      );
    },
  );
}

/// Whether the browsers know which program to start, and the button that tells them.
class _Setup extends StatefulWidget {
  const _Setup(this.link);

  final BrowserLink link;

  @override
  State<_Setup> createState() => _SetupState();
}

class _SetupState extends State<_Setup> {
  @override
  void initState() {
    super.initState();
    unawaited(widget.link.readSetup());
  }

  @override
  Widget build(BuildContext context) {
    final link = widget.link;
    final setup = link.setup;
    final problem = link.setupProblem;
    if (setup == null && problem == null) return const SizedBox.shrink();
    final works = [...?setup?.browsers.where((each) => each.works)];
    final others = [...works.where((each) => !each.own)];
    final brought = setup?.command != null;
    final (title, about) = switch (null) {
      _ when works.isEmpty && brought => (
        'The browsers cannot start Guácara yet',
        'Setting it up tells your browsers where this app’s guacara command is, for your user only.',
      ),
      _ when works.isEmpty => (
        'The browsers cannot start Guácara yet',
        'This copy of the app came without the guacara command. Where you have it, run “guacara native install” once.',
      ),
      _ when others.isNotEmpty && brought => (
        'Browsers start another copy of Guácara',
        [for (final each in others) '${each.browser}: ${each.program}']
            .join('\n'),
      ),
      _ => (
        'The browsers can start Guácara',
        works.map((each) => each.browser).join(', '),
      ),
    };
    final own = works.isNotEmpty && others.isEmpty;
    return SettingsRow(
      title: title,
      description: about,
      control: !brought
          ? null
          : TextButton(
              onPressed: () => link.setUp(!own),
              child: Text(
                own
                    ? 'Undo'
                    : works.isEmpty
                    ? 'Set up'
                    : 'Use this copy',
                semanticsLabel: own
                    ? 'Undo: the browsers no longer start Guácara'
                    : null,
              ),
            ),
      below: problem == null
          ? null
          : Text(
              problem,
              style: TextStyle(color: LookTokens.of(context).danger),
            ),
    );
  }
}
