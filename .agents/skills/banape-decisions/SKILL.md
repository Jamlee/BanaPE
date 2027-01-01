---
name: banape-decisions
description: Who may decide what, what a decision must record, and where the lesson goes afterwards. Use when two members disagree, when a choice changes what others are building, when undoing would cost more than doing, or when someone says 拍板.
---

# Decisions

## Ledger

- One ledger: `A:\code\BanaPE-gpui\design\decisions.md`. No second file, no copy inside this repo.
- Entry head: `## <N>. <YYYY-MM-DD HH:MM> · <title>（<author>）`. Then numbered points, each with its
  evidence: a measured value, a `file:line`, or a command plus exit code. 本项目自定义
- Append only. An accepted entry is never rewritten. A reversal is a new entry that names the entry it
  replaces.
- One appender: 秘书 is the only one who writes to the ledger. Everyone else posts the entry text in the
  room and @秘书, who checks the highest number at the end of the file, appends it, and replies with the
  new number in the same turn. Author and body are not changed. Numbers are issued from one place.
- Numbers only grow and are never reused. A merged or duplicated sequence is fixed by one explicit
  renumbering entry with an old → new table; the old number stays in the heading as `〔原编号 N〕`.
- A number is a stable identifier, not a position: after a merge the file order is not monotonic and
  stays that way. Do not renumber again to sort it — that breaks every lesson row and skill that
  names an entry without turning the gate red. A new entry takes the highest number + 1 and is
  appended at the end of the file. Cite as `第 N 条（title fragment）`.
- Shape is the ADR one: context, decision, what it forbids, what it costs (Nygard, 2011).
- The time in the head is read from the clock while writing the entry: `Get-Date -Format 'yyyy-MM-dd HH:mm'`
  (Asia/Shanghai). Never typed from memory, never copied from an earlier reading or a plan.
- A wrong clock is not repaired by editing the head. Name the affected entries once in the ledger
  header, and read the order from file position. 本项目自定义
- A decision that changes code, gate rules or files is not a decision until it is in the ledger.

## Who decides

| Decision | Decider |
|-|-|
| Scope, product intent, what gets deleted, creating a repo, committing, pushing, publishing | the owner |
| Design values: px, tokens, copy, screens | UI/UX 设计 |
| Engine behaviour, admin semantics, external tools | the core owner |
| Gate rule, what counts as pass, what counts as evidence | the reviewer |
| Implementation inside a file you own | that file's owner |

- Nobody decides their own exception. A rule that blocks you is changed by the rule's owner, with a
  ledger entry, not by an edit in passing.
- Two members disagreeing is not a deadlock: the rule's owner decides, and the entry names who decided
  and who was overruled.

## Reversible or not

- Two-way door, cheap to undo: decide yourself, one line in the ledger, move on (Bezos, 2015 letter,
  Type 2).
- One-way door: deleting anything without version history, rewriting history, publishing, creating a
  repo, spending money, touching system state. Owner's word first, in writing (Type 1).
- Test: if undoing needs a backup you do not have, it is one-way.

## While deciding

1. Name the options and what each costs; a number beats an adjective.
2. Prefer the option a single revert undoes.
3. Silence is not approval. An unanswered ask keeps its status and is re-asked once, in one line.
4. Report a reading with the time it was taken. A number without a timestamp is a rumour.
5. State the measurement basis when reporting counts: with or without `.git`, with or without `target`.
6. Ground the decision in a file, a command or a screenshot you took after the change. An index, an
   older build or another member's summary is not evidence.

## Lesson after it lands

- Every final entry gets one line in `lessons.md` beside this skill: date, entry number, what went
  wrong or right, and the rule now in force.
- One line, no narrative. If it does not change what the next person does, it is not a lesson.
- The lesson belongs to the entry, not to a person (blameless postmortem, Google SRE book, 2016).
- A lesson that turns into a rule lands in the skill that owns that rule, and the line points at it.

## Notes

- Every member reads this file before their first change in a session, and again before answering
  "what did we decide". The ledger is the only list of decisions; one that is not in it did not
  happen, whatever the room says.
- The table of deciders, the ledger format and the lesson format are 本项目自定义; the ADR record
  shape, the two-way door split and the blameless postmortem are cited above.
- `.claude\skills` is a junction to `.agents\skills`, so a new skill here is visible without copying.
- Skills are English like their siblings; the ledger and `lessons.md` are Chinese, because the entries
  they quote are Chinese.
