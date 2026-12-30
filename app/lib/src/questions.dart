import 'dart:async';

import 'package:caney/caney.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'access.dart';
import 'browsers.dart';
import 'core/core.dart';
import 'dialogs.dart';
import 'plain_text.dart';
import 'sharing.dart';
import 'vault.dart';

/// How long a question takes no key and no press after it comes: what a person did at that moment was meant for what
/// was there before.
const questionSettles = Duration(milliseconds: 700);

/// The most hosts of an item a question names.
const _mostHosts = 3;

/// The library refuses a change that brings more new sites than this, and names the new ones first.
const _mostSites = 10;

/// What waits for the person: a browser's question or a request of a program or a machine.
sealed class _Waiting {
  const _Waiting();

  bool same(_Waiting? other);
}

class _OfBrowser extends _Waiting {
  const _OfBrowser(this.question);
  final BrowsersQuestion question;

  @override
  bool same(_Waiting? other) =>
      other is _OfBrowser && other.question.id == question.id;
}

class _OfSharing extends _Waiting {
  const _OfSharing(this.question);
  final SharingQuestion question;

  @override
  bool same(_Waiting? other) =>
      other is _OfSharing && other.question.id == question.id;
}

enum _Answer { yes, no, noToAll }

/// What a program that asks to be allowed is given.
typedef _Given = ({MachineAccess access, bool ask});

/// Puts a dialog over [child] for each thing that waits for the person, one at a time, and takes it away when it no
/// longer waits.
class Questions extends StatefulWidget {
  const Questions({
    super.key,
    required this.link,
    required this.sharing,
    required this.vault,
    required this.child,
  });

  final BrowserLink link;
  final SharingLink sharing;
  final Vault vault;
  final Widget child;

  @override
  State<Questions> createState() => _QuestionsState();
}

class _QuestionsState extends State<Questions> {
  /// The last question answered here, of each kind: one the library still tells of must not be asked again.
  _OfBrowser? _browser;
  _OfSharing? _shared;
  var _open = false;
  var _lastOfBrowser = false;

  late final _both = Listenable.merge([widget.link, widget.sharing]);

  @override
  void initState() {
    super.initState();
    _both.addListener(_look);
    WidgetsBinding.instance.addPostFrameCallback((_) => _look());
  }

  @override
  void dispose() {
    _both.removeListener(_look);
    super.dispose();
  }

  /// What to ask next: of the two kinds in turn where both wait.
  _Waiting? _next() {
    final browser = switch (widget.link.question) {
      final question? => _OfBrowser(question),
      null => null,
    };
    final shared = switch (widget.sharing.question) {
      final question? => _OfSharing(question),
      null => null,
    };
    final one = browser == null || browser.same(_browser) ? null : browser;
    final other = shared == null || shared.same(_shared) ? null : shared;
    return _lastOfBrowser ? other ?? one : one ?? other;
  }

  Future<void> _look() async {
    if (!mounted || _open) return;
    final waiting = _next();
    if (waiting == null) return;
    _open = true;
    _lastOfBrowser = waiting is _OfBrowser;
    // False until the question has been on screen for a moment.
    final settled = ValueNotifier(false);
    final (answer, choice, given) =
        await showVaultDialog<(_Answer, int?, _Given?)>(
          context,
          widget.vault,
          label: 'A question for you',
          dismissible: (_) => settled.value,
          builder: (context) => _QuestionDialog(
            waiting,
            link: widget.link,
            sharing: widget.sharing,
            settled: settled,
          ),
        ) ??
        (_Answer.no, null, null);
    switch (waiting) {
      case _OfBrowser(:final question):
        _browser = waiting;
        // No answer from the person and the question gone: there is nothing to answer.
        if (widget.link.question?.id == question.id) {
          if (choice != null) {
            await widget.link.answerSave(question, choice);
          } else {
            await widget.link.answer(question, answer == _Answer.yes);
          }
        }
      case _OfSharing(:final question):
        _shared = waiting;
        if (widget.sharing.question?.id == question.id) {
          await switch ((answer, given)) {
            (_Answer.noToAll, _) => widget.sharing.refuseAll(question),
            (_Answer.yes, (:final access, :final ask)) => widget.sharing.allow(
              question,
              access,
              ask,
            ),
            _ => widget.sharing.answer(question, answer == _Answer.yes),
          };
        }
    }
    _open = false;
    unawaited(_look());
  }

  @override
  Widget build(BuildContext context) => widget.child;
}

/// What a question says, whatever asks.
class _Words {
  const _Words({
    required this.title,
    required this.icon,
    this.warnings = const [],
    required this.body,
    this.yes,
    required this.no,
  });

  final String title;
  final IconData icon;
  final List<String> warnings;
  final List<Widget> body;

  /// Null where there is nothing to agree to.
  final String? yes;
  final String no;
}

class _QuestionDialog extends StatefulWidget {
  const _QuestionDialog(
    this.waiting, {
    required this.link,
    required this.sharing,
    required this.settled,
  });

  final _Waiting waiting;
  final BrowserLink link;
  final SharingLink sharing;

  /// Set once it takes what the person does.
  final ValueNotifier<bool> settled;

  @override
  State<_QuestionDialog> createState() => _QuestionDialogState();
}

class _QuestionDialogState extends State<_QuestionDialog> {
  late final Listenable _source = switch (widget.waiting) {
    _OfBrowser() => widget.link,
    _OfSharing() => widget.sharing,
  };
  late final Timer _settles;
  int? _choice;
  _Given _given = (access: MachineAccess.read, ask: false);

  @override
  void initState() {
    super.initState();
    if (widget.waiting case _OfBrowser(:final question)
        when question.kind == BrowsersQuestionKind.save) {
      _choice = question.defaultChoice;
    }
    _source.addListener(_look);
    _settles = Timer(questionSettles, () => widget.settled.value = true);
  }

  @override
  void dispose() {
    _settles.cancel();
    _source.removeListener(_look);
    super.dispose();
  }

  bool get _waits => switch (widget.waiting) {
    _OfBrowser(:final question) => widget.link.question?.id == question.id,
    _OfSharing(:final question) => widget.sharing.question?.id == question.id,
  };

  /// Closes the dialog once its question no longer waits: it ran out of time, or whoever asked went.
  void _look() {
    if (_waits) {
      setState(() {});
      return;
    }
    _source.removeListener(_look);
    if (ModalRoute.of(context) case final route? when route.isActive) {
      Navigator.of(context).removeRoute(route);
    }
  }

  void _end(_Answer answer) {
    final yes = answer == _Answer.yes;
    Navigator.of(context)
        .pop((answer, yes ? _choice : null, yes && _allowing ? _given : null));
  }

  /// Takes every key while the question is new, and a key held down since before it came for as long as it is held.
  KeyEventResult _key(FocusNode _, KeyEvent event) =>
      !widget.settled.value || event is KeyRepeatEvent
      ? KeyEventResult.handled
      : KeyEventResult.ignored;

  @override
  Widget build(BuildContext context) {
    final words = switch (widget.waiting) {
      _OfBrowser(:final question) => switch (question.kind) {
        BrowsersQuestionKind.pair => _pair(context, question),
        BrowsersQuestionKind.fill => _fill(question),
        BrowsersQuestionKind.save => _save(question),
        BrowsersQuestionKind.unknown => const _Words(
          title: 'A browser asks for something this version does not know',
          icon: Icons.language,
          body: [Text('Update Guácara to answer it.')],
          no: 'Refuse',
        ),
      },
      _OfSharing(:final question) when _allowing => _allow(context, question),
      _OfSharing(:final question) => _request(question),
    };
    final (behind, same) = switch (widget.waiting) {
      _OfBrowser() => (0, 0),
      _OfSharing() => (
        widget.sharing.now?.behind ?? 0,
        widget.sharing.now?.same ?? 0,
      ),
    };
    final who = switch (widget.waiting) {
      _OfSharing(:final question) => switch (question.machine) {
        final machine? => oneLine(machine, most: 24),
        null => 'this program',
      },
      _OfBrowser() => '',
    };
    return Focus(
      canRequestFocus: false,
      skipTraversal: true,
      onKeyEvent: _key,
      child: ValueListenableBuilder(
        valueListenable: widget.settled,
        builder: (context, settled, dialog) =>
            AbsorbPointer(absorbing: !settled, child: dialog),
        child: ShellDialog(
          title: words.title,
          leading: Icon(words.icon),
          body: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: [
              Warnings(words.warnings),
              ...words.body,
              if (behind > 0)
                Padding(
                  padding: const EdgeInsets.only(top: 12),
                  child: Text(
                    behind == 1 ? '1 more waits.' : '$behind more wait.',
                    style: TextStyle(color: LookTokens.of(context).muted),
                  ),
                ),
            ],
          ),
          actions: [
            if (same > 0)
              TextButton(
                onPressed: () => _end(_Answer.noToAll),
                child: Text('Refuse all from $who'),
              ),
            ...choices(
              warned: words.warnings.isNotEmpty,
              no: words.no,
              onNo: () => _end(_Answer.no),
              yes: words.yes,
              onYes:
                  _saving && _choice == null ||
                      _allowing && _given.access == MachineAccess.none
                  ? null
                  : () => _end(_Answer.yes),
            ),
          ],
        ),
      ),
    );
  }

  bool get _saving => switch (widget.waiting) {
    _OfBrowser(:final question) => question.kind == BrowsersQuestionKind.save,
    _OfSharing() => false,
  };

  bool get _allowing => switch (widget.waiting) {
    _OfBrowser() => false,
    _OfSharing(:final question) => question.wants == SharingQuestionWants.allow,
  };

  _Words _allow(BuildContext context, SharingQuestion question) => _Words(
    title: 'Let a program use your vaults?',
    icon: Icons.apps_outlined,
    yes: 'Allow',
    no: 'Do not allow',
    body: [
      ..._program(question.programPath ?? question.program),
      if (question.programId case final id?) Fact('Its id', [oneLine(id)]),
      const SizedBox(height: 12),
      AccessChoice(
        selected: _given.access,
        onChanged: (access) =>
            setState(() => _given = (access: access, ask: _given.ask)),
      ),
      CheckboxListTile(
        contentPadding: EdgeInsets.zero,
        controlAffinity: ListTileControlAffinity.leading,
        title: const Text('Ask me each time'),
        value: _given.ask,
        onChanged: (ask) =>
            setState(() => _given = (access: _given.access, ask: ask ?? false)),
      ),
      Text(
        'You are asked once. To change your answer, go to Other programs in the settings.',
        style: TextStyle(color: LookTokens.of(context).muted),
      ),
    ],
  );

  _Words _save(BrowsersQuestion question) {
    final vaults = question.vaults ?? const [];
    final updates = question.updates ?? const [];
    final named = [
      for (final update in updates)
        'Update ${oneLine(update.title, most: 60)} in ${oneLine(update.vault, most: 40)}',
    ];
    final labels = [
      for (final vault in vaults) 'New login in ${oneLine(vault)}',
      for (final (index, update) in updates.indexed)
        named.where((name) => name == named[index]).length > 1
            ? '${named[index]} (${oneLine(update.item, most: 40)})'
            : named[index],
    ];
    return _Words(
      title: 'Save this login?',
      icon: Icons.language,
      no: 'Cancel',
      yes: (_choice ?? -1) >= vaults.length ? 'Update password' : 'Save',
      body: [
        Fact('Site', [
          oneLine(question.site ?? '', most: 120, keepEnd: true),
        ], whole: true),
        Fact('User name', [oneLine(question.username ?? 'None supplied')]),
        Fact('Calls itself', [oneLine(question.browser)]),
        DropdownButton<int>(
          value: _choice,
          isExpanded: true,
          menuMaxHeight: 280,
          hint: const Text('Choose a vault or login'),
          items: [
            for (final (index, label) in labels.indexed)
              DropdownMenuItem(
                value: index,
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
          ],
          onChanged: (choice) => setState(() => _choice = choice),
        ),
      ],
    );
  }
}

/// Where a program runs from, over as many lines as it takes: its name comes last.
List<Widget> _program(String? path) => [
  Fact(
    'Runs from',
    [oneLine(path ?? 'not known', most: 240, keepEnd: true)],
    note: path == null ? null : 'as the system says',
    whole: true,
  ),
];

_Words _pair(BuildContext context, BrowsersQuestion question) => _Words(
  title: 'Pair this browser?',
  icon: Icons.language,
  yes: 'Pair',
  no: 'Do not pair',
  body: [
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
    const SizedBox(height: 12),
    Fact('Calls itself', [oneLine(question.browser)]),
    const SizedBox(height: 6),
    Text(
      'A paired browser may ask which logins match the site in front of you, for the one you choose, and to save one. '
      'You can remove it in the settings.',
      style: TextStyle(color: LookTokens.of(context).muted),
    ),
  ],
);

_Words _fill(BrowsersQuestion question) {
  final hosts = question.savedFor ?? const <String>[];
  final exposed = question.exposed ?? false;
  final related = question.related ?? false;
  final shown = [for (final host in hosts.take(_mostHosts)) oneLine(host)];
  final more = hosts.length - shown.length + (question.moreHosts ?? 0);
  return _Words(
    title: 'Fill this login?',
    icon: Icons.language,
    yes: 'Fill it',
    no: 'Do not fill',
    warnings: [
      if (!related)
        'This login is not saved for this page. A page that looks like another one is how passwords are stolen.'
      else if (!exposed)
        'The page is another address of the site this login is saved for.',
      if (exposed) 'The page is not encrypted (http): anyone on the way can read what is filled in.',
    ],
    body: [
      Fact('Page', [
        oneLine(question.site ?? '', most: 120, keepEnd: true),
      ], whole: true),
      Fact('Login', [oneLine(question.title ?? '')]),
      Fact('Vault', [oneLine(question.vault ?? '')]),
      Fact(
        'Saved for',
        shown,
        note: switch ((shown.isEmpty, more)) {
          (true, 0) => 'no site',
          (true, _) => '$more that cannot be shown',
          (false, 0) => null,
          (false, _) => 'and $more more',
        },
      ),
      Fact('Asked by', [oneLine(question.browser)]),
    ],
  );
}

_Words _request(SharingQuestion question) {
  final machine = question.machine;
  final signs = question.wants == SharingQuestionWants.sign;
  final reads = question.wants == SharingQuestionWants.read;
  final secret = question.privateKey ?? false;
  final fields = question.fields ?? const <String>[];
  final sites = question.sites;
  final dropped = question.dropped ?? const <String>[];
  final changes = question.wants == SharingQuestionWants.change;
  final removes = question.wants == SharingQuestionWants.remove;
  // Every one is shown of a change, which the library keeps short; whoever reads may name more than fit.
  final most = reads ? 5 : fields.length;
  final who = machine == null ? 'a program' : 'another machine';
  final (title, yes, no) = switch (question.wants) {
    SharingQuestionWants.sign => (
      'Use this key to sign in?',
      'Use it',
      'Do not use it',
    ),
    SharingQuestionWants.read => (
      machine == null
          ? 'Give this secret?'
          : 'Give this secret to another machine?',
      'Give it',
      'Do not give it',
    ),
    SharingQuestionWants.add => (
      'Let $who add this item?',
      'Add it',
      'Do not add it',
    ),
    SharingQuestionWants.change => (
      'Let $who change this item?',
      'Change it',
      'Do not change it',
    ),
    SharingQuestionWants.remove => (
      'Let $who remove this item?',
      'Remove it',
      'Keep it',
    ),
    // Asked with a level to choose, before this.
    SharingQuestionWants.allow => ('Let $who in?', 'Allow', 'Do not allow'),
  };
  return _Words(
    title: title,
    icon: signs ? Icons.vpn_key_outlined : Icons.devices_outlined,
    yes: yes,
    no: no,
    warnings: [
      if (secret)
        'This hands over the private key itself: whoever has it can use it for ever, without asking. What '
            'only signs in with the key does not need it.',
      if (changes && sites != null) 'It also says which sites this login is filled in on. A wrong one there gets the password.',
      if (removes) 'An item that is removed may not come back.',
    ],
    body: [
      Fact(
        signs
            ? 'Key'
            : reads
            ? 'Secret'
            : 'Item',
        [oneLine(question.title ?? question.item)],
      ),
      if ((changes || removes) &&
          question.title != null &&
          question.title != question.item)
        Fact('Stored as', [oneLine(question.item)]),
      if (question.renamed case final renamed?)
        Fact('New name', [oneLine(renamed)]),
      Fact('Vault', [oneLine(question.vault)]),
      if (!signs && fields.isNotEmpty)
        Fact(
          reads ? 'Fields' : 'Sets',
          [for (final field in fields.take(most)) oneLine(field, most: 40)],
          note: fields.length > most
              ? 'and ${fields.length - most} more'
              : null,
        ),
      if (dropped.isNotEmpty)
        Fact('Removes', [
          for (final field in dropped) oneLine(field, most: 40),
        ]),
      if (question.becomes case final kind?)
        Fact('Becomes', [oneLine(kind, most: 40)]),
      if (sites != null)
        Fact(
          'Sites',
          [
            for (final site in sites.take(_mostSites))
              oneLine(site, most: 120, keepEnd: true),
          ],
          note: sites.isEmpty
              ? 'none from now on'
              : sites.length > _mostSites
              ? 'and ${sites.length - _mostSites} more it has now'
              : null,
          whole: true,
        ),
      if (machine != null)
        Fact('Machine', [oneLine(machine)])
      else
      // One that proved no key is told only by where it runs from.
      if (question.programId == null)
        ..._program(question.program)
      else ...[
        Fact('Program', [oneLine(question.program ?? 'not known')]),
        ..._program(question.programPath),
      ],
      if (question.machineId ?? question.programId case final id?)
        Fact('Its id', [oneLine(id)]),
      if (question.askedFirst case final id?)
        Fact(
          'Passes on what is asked by',
          [oneLine(id)],
          note: machine == null
              ? 'as this program says'
              : 'as that machine says',
        ),
    ],
  );
}
