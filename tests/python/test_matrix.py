"""A-group acceptance through the public controller. One pytest item per cell."""

from typing import Any

import pytest

from game_python import Game, load_record, new_game, restore

R, B = "Fascist", "Liberal"
type Action = str | dict[str, Any]

QUOTAS = {5: (3, 1), 6: (4, 1), 7: (4, 2), 8: (5, 2), 9: (5, 3), 10: (6, 3)}
BOARDS = {
    5: (None, None, "Peek", "Execute", "Execute"),
    6: (None, None, "Peek", "Execute", "Execute"),
    7: (None, "Investigate", "SpecialElection", "Execute", "Execute"),
    8: (None, "Investigate", "SpecialElection", "Execute", "Execute"),
    9: ("Investigate", "Investigate", "SpecialElection", "Execute", "Execute"),
    10: ("Investigate", "Investigate", "SpecialElection", "Execute", "Execute"),
}


def start(n: int, deck: list[str], p: int = 0, swap: int = 0) -> Game:
    f = QUOTAS[n][1]
    roles = ["Hitler"] + [R] * f + [B] * (n - f - 1)
    roles[0], roles[swap] = roles[swap], roles[0]
    return new_game(n, seed=7, opening={"president": p, "roles": roles, "deck": deck})


def advance(g: Game, seat: int, action: Action, order: list[str] | None = None):
    if order is None:
        view = g.step(seat, action)
    else:
        view = g.step_with_shuffle(seat, action, order)
    piles = g.policies()
    for color, total in ((R, 11), (B, 6)):
        assert (
            sum(piles[k].count(color) for k in ("hand", "draw", "discarded"))
            + view["public"][color.lower()]
            == total
        )
    return view


def reject(g: Game, s: int, a: Action, error: str = "IllegalAction"):
    before = g.snapshot()
    with pytest.raises(ValueError, match=f"^{error}$"):
        g.step(s, a)
    assert g.snapshot() == before


def vote(
    g: Game, n: int, p: int, c: int, yes: bool, dead: set[int] | None = None
) -> None:
    dead = dead or set()
    advance(g, p, {"Nominate": c})
    for s in range(n):
        if s not in dead:
            advance(g, s, {"Vote": "Yes" if yes else "No"})


def chaos(g: Game, n: int, rounds: int):
    for i in range(rounds * 3):
        vote(g, n, i % n, (i + 1) % n, False)
        state = g.observe(0)["public"]
        assert state["tracker"] == (i + 1) % 3
        assert state["last_government"] is None
        if not g.is_terminal():
            assert state["phase"] == "Nomination"


def ended(g: Game, n: int, winner: str, reason: str):
    result = {"winner": winner, "reason": reason}
    assert g.outcome() == result
    for s in range(n):
        assert g.observe(s)["history"].count({"Ended": result}) == 1
        assert g.legal_actions(s) == []
        reject(g, s, {"Vote": "Yes"})
    saved = g.snapshot()
    assert restore(saved).snapshot() == saved
    assert load_record(g.record()).at(g.position()).snapshot() == saved


@pytest.mark.parametrize("n", range(5, 11))
@pytest.mark.parametrize(
    "scenario",
    [
        "setup_and_terms",
        "chaos_blue",
        "chaos_red",
        "threshold",
        "paired",
        "ballots",
        "recycle",
        "veto_two",
        "execution",
    ],
)
def test_matrix(n: int, scenario: str):
    globals()[scenario](n)


def test_rejects_unsupported_configurations():
    for bad in (0, 4, 11):
        with pytest.raises(ValueError, match="^Players$"):
            new_game(bad)
    with pytest.raises(ValueError, match="^Rules$"):
        new_game(5, rules=2)
    with pytest.raises(ValueError, match="^Group$"):
        new_game(5, group="B")


def setup_and_terms(n: int):
    g = new_game(n)
    opening = g.opening()
    lib, fas = QUOTAS[n]
    assert len(opening["roles"]) == n
    assert opening["roles"].count(B) == lib
    assert opening["roles"].count(R) == fas
    assert opening["roles"].count("Hitler") == 1
    assert len(opening["deck"]) == 17
    assert opening["deck"].count(B) == 6
    assert opening["deck"].count(R) == 11
    p = opening["president"]
    assert 0 <= p < n
    reproduced = new_game(n, seed=g.seed())
    assert reproduced.opening() == opening

    for seat, role in enumerate(opening["roles"]):
        known = g.observe(seat)["known_roles"]
        expected = [None] * n
        expected[seat] = role
        if role == R or (role == "Hitler" and n <= 6):
            for other, other_role in enumerate(opening["roles"]):
                if other_role != B:
                    expected[other] = other_role
        assert known == expected

    # Term limits survive two consecutive failed elections and apply only to
    # chancellor nomination; at 5 seats only the last chancellor is limited.
    deck = [B, R, R] * 5 + [B, R]
    t = start(n, deck, p=0)
    vote(t, n, 0, 1, True)
    advance(t, 0, {"Discard": B})
    advance(t, 1, {"Discard": R})
    if n >= 9:
        advance(t, 0, {"Investigate": 2})
    for failed_p in (1, 2):
        expected_gov = {"president": 0, "chancellor": 1}
        assert t.observe(failed_p)["public"]["last_government"] == expected_gov
        legal = t.legal_actions(failed_p)
        assert {"Nominate": 1} not in legal
        reject(t, failed_p, {"Nominate": 1})
        if n == 5:
            assert {"Nominate": 0} in legal
        else:
            assert {"Nominate": 0} not in legal
            reject(t, failed_p, {"Nominate": 0})
        vote(t, n, failed_p, 3, False)
    assert t.observe(3)["public"]["tracker"] == 2
    assert t.observe(3)["public"]["last_government"] == {
        "president": 0,
        "chancellor": 1,
    }


def chaos_blue(n: int):
    g = start(n, [B] * 6 + [R] * 11)
    chaos(g, n, 5)
    ended(g, n, B, "FiveLiberal")


def chaos_red(n: int):
    g = start(n, [R] * 11 + [B] * 6)
    chaos(g, n, 6)
    ended(g, n, R, "SixFascist")


def threshold(n: int):
    for count in (2, 3):
        p, c = 3 * count % n, (3 * count + 1) % n
        for hitler in (True, False):
            g = start(n, [R] * 11 + [B] * 6, swap=c if hitler else p)
            chaos(g, n, count)
            vote(g, n, p, c, True)
            if count == 3 and hitler:
                assert len(g.policies()["draw"]) == 14
                ended(g, n, R, "HitlerElected")
                continue
            assert g.observe(p)["hand"] == [R] * 3
            if count == 2:
                for s in (p, c):
                    assert g.legal_actions(s) == [{"Discard": R}]
                    advance(g, s, {"Discard": R})
                assert g.observe(p)["public"]["phase"] == {
                    "Executive": "Peek" if n <= 6 else "SpecialElection"
                }
            assert g.outcome() is None
            for s in range(n):
                assert g.observe(s)["history"].count({"NotHitler": c}) == int(
                    count == 3
                )


def same_input(left: Game, right: Game, s: int):
    assert left.observe(s) == right.observe(s)
    assert left.legal_actions(s) == right.legal_actions(s)
    for game in (left, right):
        reject(game, s, {"Execute": 0})


def paired(n: int):
    deck = [B, R, R] + [B] * 5 + [R] * 9
    left = start(n, deck)
    other = start(n, deck, swap=1)
    same_input(left, other, n - 1)
    informed = 2 if n >= 7 else 1
    assert (
        left.observe(informed)["known_roles"] != other.observe(informed)["known_roles"]
    )

    # Ordinary fascist president. The other fascist (Hitler at small tables)
    # never receives cards, and both governments enact blue.
    other = start(n, [B, B, R] + [B] * 4 + [R] * 10, p=1)
    left = start(n, deck, p=1)
    ally = 2 if n >= 7 else 0
    same_input(left, other, 1)
    c = n - 1
    for g, hand, discard in ((left, [B, R, R], R), (other, [B, B, R], B)):
        vote(g, n, 1, c, True)
        for s in range(n):
            assert g.observe(s)["hand"] == (hand if s == 1 else [])
        for extra in (
            {"Pass": [R, B]},
            {"Discard": R, "order": [B, R]},
            {"Message": "blue"},
        ):
            reject(g, 1, extra, "InvalidInput")
        advance(g, 1, {"Discard": discard})
        for s in range(n):
            assert g.observe(s)["hand"] == ([B, R] if s == c else [])
        reject(g, c, {"Message": "blue"}, "InvalidInput")
        advance(g, c, {"Discard": R})
        for s in range(n):
            assert g.observe(s)["history"][-1] == {"Enacted": B}
    same_input(left, other, ally)
    same_input(left, other, c)
    assert left.observe(1)["history"] != other.observe(1)["history"]

    # Change only the first secret discard. Both chancellors enact red.
    left = start(n, deck, p=1)
    vote(left, n, 1, c, True)
    other = restore(left.snapshot())
    for g, a, b in ((left, B, R), (other, R, B)):
        advance(g, 1, {"Discard": a})
        advance(g, c, {"Discard": b})
    same_input(left, other, ally)
    assert left.observe(c)["history"] != other.observe(c)["history"]


def ballots(n: int):
    blank = start(n, [B] * 6 + [R] * 11)
    advance(blank, 0, {"Nominate": 1})
    for majority in (False, True):
        yes = n // 2 + int(majority)
        votes = [[s, "Yes" if s < yes else "No"] for s in range(n)]
        for order in (range(n - 1), reversed(range(n - 1))):
            g = blank.fork()
            for s in order:
                advance(g, s, {"Vote": votes[s][1]})
                assert g.observe(s)["history"][-1] == {"Voted": votes[s][1]}
                reject(g, s, {"Vote": "Yes"})
                same_input(blank, g, n - 1)
            advance(g, n - 1, {"Vote": "No"})
            for s in range(n):
                events = g.observe(s)["history"]
                assert {"Revealed": {"votes": votes, "elected": majority}} in events
                assert g.observe(s)["public"]["tracker"] == int(not majority)


def recycle(n: int):
    deck = [B, R, R] * 5 + [R, B]
    order = [R, B, R] * 4
    powers = "Peek" if n <= 6 else "SpecialElection"
    for early in [False, True] if n <= 6 else [False]:
        g = start(n, deck, swap=2)
        for i, c in enumerate([2, 3, 4, 0, 1]):
            vote(g, n, i, c, True)
            advance(g, i, {"Discard": B if (i < 3 if early else i >= 2) else R})
            if i == 4:
                assert g.policies()["draw"] == [R, B]
                assert g.shuffles() == []
            view = advance(g, c, {"Discard": R}, order if i == 4 else None)
            expected = None
            if (i == 2 and early) or (i == 4 and not early):
                expected = powers
            elif (n >= 9 and i == 2) or (n >= 7 and i == 3):
                expected = "Investigate"
            assert view["public"]["phase"] == (
                {"Executive": expected} if expected else "Nomination"
            )
            if expected == "Investigate":
                advance(g, i, {"Investigate": i - 2})
            if expected == "Peek":
                advance(g, i, "Peek")
        assert g.shuffles() == [order]
        assert g.policies() == {"draw": order, "discarded": [], "hand": []}
        if n <= 6:
            peeker = 2 if early else 4
            event = {"Peeked": [B, R, R] if early else order[:3]}
            for s in range(n):
                assert (event in g.observe(s)["history"]) == (s == peeker)
            vote(g, n, 5 % n, 3, True)
            assert g.observe(5 % n)["hand"] == order[:3]
        assert load_record(g.record()).at(g.position()).snapshot() == g.snapshot()


def veto_two(n: int):
    g = start(n, [R] * 5 + [B, R, R] * 3 + [B] * 3)
    chaos(g, n, 5)
    for i in [15, 16]:
        vote(g, n, i % n, (i + 1) % n, False)
    p = 17 % n
    c = 1 if p != 1 else 2
    vote(g, n, p, c, True)
    advance(g, p, {"Discard": R})
    advance(g, c, "RequestVeto")
    branch = restore(g.snapshot()).fork()
    assert advance(branch, p, "RejectVeto")["public"]["tracker"] == 2
    reject(branch, c, "RequestVeto")
    state = advance(branch, c, {"Discard": R})["public"]
    assert (state["tracker"], state["liberal"], state["fascist"]) == (0, 1, 5)
    assert state["last_government"] == {"president": p, "chancellor": c}
    assert advance(g, p, "AcceptVeto")["public"]["last_government"] is None
    assert g.observe(0)["public"]["tracker"] == 0
    assert len(g.policies()["draw"]) == 8


def _assert_unavailable_powers(g: Game, p: int, allowed: str | None):
    candidates: list[Action] = [
        {"Investigate": (p + 1) % g.observe(p)["public"]["players"]},
        {"SpecialElection": (p + 1) % g.observe(p)["public"]["players"]},
        "Peek",
        {"Execute": (p + 1) % g.observe(p)["public"]["players"]},
    ]
    for action in candidates:
        name = action if isinstance(action, str) else next(iter(action))
        if name != allowed:
            reject(g, p, action)


def execution(n: int):
    deck = [B, R, R] * 5 + [B, R]
    board = BOARDS[n]
    left = start(n, deck, p=n - 1)
    # Swap seat 1 (Fascist) and seat 4 (Liberal); seat 2 and seat 3 stay Liberal
    # in both games so paired execution views must remain identical.
    f = QUOTAS[n][1]
    alt_roles = ["Hitler"] + [R] * f + [B] * (n - f - 1)
    alt_roles[1], alt_roles[4] = alt_roles[4], alt_roles[1]
    right = new_game(
        n, seed=7, opening={"president": n - 1, "roles": alt_roles, "deck": deck}
    )

    for g in (left, right):
        # 1st red: (n-1, 1)
        vote(g, n, n - 1, 1, True)
        advance(g, n - 1, {"Discard": B})
        view = advance(g, 1, {"Discard": R})
        expected = {"Executive": board[0]} if board[0] else "Nomination"
        assert view["public"]["phase"] == expected
        _assert_unavailable_powers(g, n - 1, board[0])
        if board[0] == "Investigate":
            if g is left:
                # Hitler and ordinary Fascist return the same party card.
                inv_h = g.fork()
                inv_f = g.fork()
                assert inv_h.step(n - 1, {"Investigate": 0})["history"][-1] == {
                    "PartyRevealed": R
                }
                assert inv_f.step(n - 1, {"Investigate": 2})["history"][-1] == {
                    "PartyRevealed": R
                }
            view = advance(g, n - 1, {"Investigate": 2})
            assert view["history"][-1] == {"PartyRevealed": R}
            for s in range(n):
                if s != n - 1:
                    assert {"PartyRevealed": R} not in g.observe(s)["history"]

        # 2nd red: (0, 2)
        vote(g, n, 0, 2, True)
        advance(g, 0, {"Discard": B})
        view = advance(g, 2, {"Discard": R})
        expected = {"Executive": board[1]} if board[1] else "Nomination"
        assert view["public"]["phase"] == expected
        _assert_unavailable_powers(g, 0, board[1])
        if board[1] == "Investigate":
            if n >= 9:
                assert {"Investigate": 2} not in g.legal_actions(0)
                reject(g, 0, {"Investigate": 2})
            inv_lib = 3 if n <= 8 else 5
            view = advance(g, 0, {"Investigate": inv_lib})
            assert view["history"][-1] == {"PartyRevealed": B}
            for s in range(n):
                if s != 0:
                    assert {"PartyRevealed": B} not in g.observe(s)["history"]

        # 3rd red: (1, 3)
        vote(g, n, 1, 3, True)
        advance(g, 1, {"Discard": B})
        view = advance(g, 3, {"Discard": R})
        expected = {"Executive": board[2]} if board[2] else "Nomination"
        assert view["public"]["phase"] == expected
        _assert_unavailable_powers(g, 1, board[2])
        if board[2] == "Peek":
            view = advance(g, 1, "Peek")
            assert view["history"][-1] == {"Peeked": [B, R, R]}
            for s in range(n):
                if s != 1:
                    assert {"Peeked": [B, R, R]} not in g.observe(s)["history"]
        else:
            reject(g, 1, {"SpecialElection": 1})
            if g is left:
                # Special election targeting term-limited seat 3 is allowed and
                # restores rotation to seat 2 after either vote result.
                for yes in (False, True):
                    sp = g.fork()
                    advance(sp, 1, {"SpecialElection": 3})
                    reject(sp, 3, {"Nominate": 1})
                    vote(sp, n, 3, 4, yes)
                    if yes:
                        advance(sp, 3, {"Discard": B})
                        advance(sp, 4, {"Discard": R})
                        advance(sp, 3, {"Execute": 0})
                    else:
                        assert sp.observe(2)["public"]["president"] == 2
            # Targeting normal next seat (2) lets seat 2 run twice in a row.
            advance(g, 1, {"SpecialElection": 2})

        # 4th red: (2, 4) -> Execute
        vote(g, n, 2, 4, True)
        advance(g, 2, {"Discard": B})
        reject(g, 4, "RequestVeto")
        view = advance(g, 4, {"Discard": R})
        assert view["public"]["phase"] == {"Executive": "Execute"}
        _assert_unavailable_powers(g, 2, "Execute")
        reject(g, 3, {"Execute": 4})
        reject(g, 2, {"Execute": 2})
        reject(g, 2, {"Execute": n})

    # Executing Hitler ends immediately with Liberal victory.
    hitler_branch = left.fork()
    advance(hitler_branch, 2, {"Execute": 0})
    ended(hitler_branch, n, B, "HitlerExecuted")

    # Paired execution of Liberal (left) vs ordinary Fascist (right).
    for g in (left, right):
        advance(g, 2, {"Execute": 4})
        assert g.legal_actions(4) == []
        reject(g, 4, {"Vote": "Yes"})
    lib_observer = 3 if n <= 8 else 5
    same_input(left, right, lib_observer)
    if n <= 6:
        same_input(left, right, 2)
    else:
        assert left.observe(2)["known_roles"] != right.observe(2)["known_roles"]

    # Dead seat is skipped in rotation and excluded from voting majority.
    dead = {4}
    fifth_p = 3 if n <= 6 else 2
    assert left.observe(fifth_p)["public"]["president"] == fifth_p
    fifth_c = 1
    assert {"Nominate": 4} not in left.legal_actions(fifth_p)
    reject(left, fifth_p, {"Nominate": 4})
    advance(left, fifth_p, {"Nominate": fifth_c})
    living = [s for s in range(n) if s not in dead]
    reject(left, 4, {"Vote": "Yes"})
    yes_count = len(living) // 2 + 1
    for i, s in enumerate(living):
        advance(left, s, {"Vote": "Yes" if i < yes_count else "No"})
    assert left.observe(fifth_p)["public"]["phase"] == "PresidentDiscard"
    advance(left, fifth_p, {"Discard": B})
    reject(left, fifth_c, "RequestVeto")
    view = advance(left, fifth_c, {"Discard": R})
    assert view["public"]["phase"] == {"Executive": board[4]}
    reject(left, fifth_p, {"Execute": 4})

    # 2nd execution brings 5-seat -> 3, 6-seat -> 4, 7-seat -> 5 living players.
    # Board remains locked to opening n; living <= 5 limits only last chancellor.
    second_target = 2 if n <= 6 else 3
    advance(left, fifth_p, {"Execute": second_target})
    dead.add(second_target)
    next_p = left.observe(0)["public"]["president"]
    assert next_p not in dead
    legal = left.legal_actions(next_p)
    assert {"Nominate": fifth_c} not in legal
    reject(left, next_p, {"Nominate": fifth_c})
    if n <= 7:
        assert {"Nominate": fifth_p} in legal
    else:
        assert {"Nominate": fifth_p} not in legal
        reject(left, next_p, {"Nominate": fifth_p})
