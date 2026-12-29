import 'dart:async';

import 'package:caney/caney.dart';
import 'package:flutter/foundation.dart';

import 'core/core.dart';

/// What the app lets others use: programs its SSH keys, paired machines and programs what each was given. The library keeps what is
/// on and serves it; this asks it again and again for what waits for the person.
class SharingLink extends ChangeNotifier {
  SharingLink(this.core, {this._notices}) {
    unawaited(refresh());
  }

  /// How often the library is asked while something is on. A person waits for the dialog this brings.
  static const every = Duration(milliseconds: 500);

  static const _notice = 'request';

  final Core core;

  /// Shows what waits while no window of the app is looked at; null shows nothing.
  final NotifyWhenAway? _notices;

  Sharing? _now;
  String? _failed;
  Timer? _next;
  var _over = false;

  /// As it stood when it was last asked; null before the first answer.
  Sharing? get now => _now;

  /// Why the library could not be asked.
  String? get failed => _failed;

  /// The request that waits for the person.
  SharingQuestion? get question => _now?.question;

  /// Asks the library now, after something changed.
  Future<void> refresh() => _take(core.sharing);

  /// Gives the person's answer to [question], one that may no longer wait.
  Future<void> answer(SharingQuestion question, bool yes) =>
      _take(() => core.answerRequest(question.id, yes));

  /// Lets the program of [question] do what [access] says, asking the person each time where [ask] says so.
  Future<void> allow(
    SharingQuestion question,
    MachineAccess access,
    bool ask,
  ) => _take(() => core.allowProgram(question.id, access, ask));

  /// Refuses [question] and all that wait from the same machine or program.
  Future<void> refuseAll(SharingQuestion question) =>
      _take(() => core.refuseRequests(question.id));

  Future<void> _take(Future<Sharing> Function() ask) async {
    _next?.cancel();
    Sharing? now;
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
    final on = [
      _now?.keys.on,
      _now?.machines.on,
      _now?.programs.on,
      _now?.web?.on,
    ].contains(true);
    _next = on ? Timer(every, refresh) : null;
  }

  // What is asked for is for the dialog alone: a notice may be read by anyone at the screen.
  void _tell(Sharing? before, Sharing now) {
    final question = now.question;
    if (question == null || question.id == before?.question?.id) return;
    unawaited(
      _notices?.show(
        AppNotice(
          id: _notice,
          title: question.machine != null
              ? 'A machine asks for something'
              : question.wants == SharingQuestionWants.sign
              ? 'A program asks to use a key'
              : 'A program asks for something',
          body: 'Open Guácara to answer.',
        ),
      ),
    );
  }

  @override
  void dispose() {
    _over = true;
    _next?.cancel();
    super.dispose();
  }
}
