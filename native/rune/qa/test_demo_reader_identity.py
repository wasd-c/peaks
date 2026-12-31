"""Unit tests for fixture identity admission only; never start a bridge."""
import ast
import importlib.util
import json
from pathlib import Path
import unittest

leaf = Path(__file__).with_name("demo-reader-identity.py")
spec = importlib.util.spec_from_file_location("demo_reader_identity", leaf)
unit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(unit)


def snapshot(id_=1):
    return {"id": id_, "result": {
        "locked": False, "hasPasscode": True, "pinMode": "unlock", "settings": {"streamerMode": False},
        "accounts": [
            {"id":"own-aureline","owned":True,"riotId":"Aur\u00e9l\u00efne#EUW"},
            {"id":"own-peaks","owned":True,"riotId":"peaks#0001"},
            {"id":"own-serein","owned":True,"riotId":"serein#quiet"},
        ], "activeAccountId": "own-aureline",
        "followed": [{"displayName":"not-for-reader"}],
        "currentMatch":{"game":"VALORANT","providerPayload":"not-for-reader"},
    }}


def activity(id_, game="VALORANT", *match_ids):
    return {"id": id_, "result": {
        "matches":[{"id": match, "game": game, "players":[{"name":"not-for-reader"}]} for match in match_ids],
        "connectionDays":[], "identities":[], "ranks":[],
    }}


def request(id_, command, **payload):
    return {"id":id_, "command":command,"payload":payload}


def report(id_):
    return {"id":id_,"result":{
        "id":"v-1","game":"VALORANT","result":"Win","map":"Abyss","mode":"Competitive",
        "score":"13 \u2014 8","delta":"+21 RR","teams":[{"players":[{"riotId":"not-for-reader","puuid":"not-for-reader"}]}],
        "refresh_token":"not-for-reader",
    }}


class DemoReaderIdentityTests(unittest.TestCase):
    def setUp(self):
        self.gate = unit.DemoReaderIdentity()
        self.receipt, state = self.gate.accept_snapshot(1, snapshot())
        self.first, self.second, self.third = [row["id"] for row in state["result"]["accounts"]]
        self.assertEqual(self.first, state["result"]["activeAccountId"])
        output = json.dumps(state)
        self.assertNotIn("not-for-reader", output)
        self.assertNotIn("own-", output)
        self.assertNotIn("#", output)
        self.assertRegex(self.first,r"^account-[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$")

    def history(self, id_=2, alias=None, reply=None):
        ticket, wire = self.gate.admit(self.receipt, request(id_,"account_activity",accountId=alias or self.first))
        result = self.gate.complete(ticket, reply or activity(id_,"VALORANT","v-2","v-1"))
        return wire, result

    def test_exact_fixture_facts_match_the_pinned_python_source_without_importing_it(self):
        def function(path, name):
            parsed = ast.parse(path.read_text(encoding="utf-8"))
            return next(node for node in parsed.body if isinstance(node, ast.FunctionDef) and node.name == name)

        def literal_keys(row, selected):
            return {key.value: ast.literal_eval(value)
                    for key, value in zip(row.keys, row.values) if key.value in selected}

        root = leaf.resolve().parents[3]
        mock = root / "src/peaks/application/demo_data.py"
        bridge = root / "src/peaks/bridge.py"
        fixture = function(mock, "_matches")
        groups = {}
        for node in fixture.body:
            if isinstance(node, ast.If):
                kind = ast.literal_eval(node.test.comparators[0])
                groups[kind] = node.body[0].value.elts
            elif isinstance(node, ast.Return):
                groups["league"] = node.value.elts
        ids = {kind: tuple(literal_keys(row, {"id"})["id"] for row in rows)
               for kind, rows in groups.items()}
        state = function(mock, "demo_accounts").body[0].value.elts
        source_roster = {}
        for row in state:
            keys = literal_keys(row, {"id", "riotId", "owned"})
            self.assertIs(keys["owned"], True)
            matches = next(value for key, value in zip(row.keys, row.values) if key.value == "matches")
            source_roster[keys["id"]] = (keys["riotId"], ids[ast.literal_eval(matches.args[0])])
        self.assertEqual(source_roster, unit._ROSTER)

        game_lookup = ast.literal_eval(function(bridge, "_game").body[-1].value.func.value)
        match_fn = function(bridge, "_match")
        result_lookup = ast.literal_eval(next(
            node.value.func.value for node in match_fn.body if isinstance(node, ast.Assign)
            and any(isinstance(target, ast.Name) and target.id == "result_label" for target in node.targets)
        ))
        source_reports = {}
        for rows in groups.values():
            for node in rows:
                row = literal_keys(node, set(unit._REPORT_FIELDS) | {"id"})
                row["game"] = game_lookup.get(row["game"].lower().replace("-", "_").replace(" ", "_"), row["game"])
                row["result"] = result_lookup.get(row["result"].lower(), "Recent match")
                source_reports[row["id"]] = tuple(row[key] for key in unit._REPORT_FIELDS)
        self.assertEqual(source_reports, unit._REPORTS)

    def test_exact_follows_history_from_same_owned_account_and_rewrites_only_account_id(self):
        wire, result = self.history()
        self.assertEqual(wire, request(2,"account_activity",accountId="own-aureline"))
        self.assertEqual([x["id"] for x in result["result"]["matches"]], ["v-2","v-1"])
        self.assertNotIn("not-for-reader", json.dumps(result))
        incoming = request(3,"account_match",accountId=self.first,matchId="v-1")
        ticket, wire = self.gate.admit(self.receipt,incoming)
        self.assertEqual(wire, request(3,"account_match",accountId="own-aureline",matchId="v-1"))
        self.assertEqual(incoming["payload"]["accountId"],self.first)
        reply = self.gate.complete(ticket, report(3))
        self.assertEqual(reply["result"]["score"],"13 \u2014 8")
        self.assertNotIn("not-for-reader", json.dumps(reply))
        self.assertNotIn("teams",reply["result"])

    def test_unknown_stale_unseen_foreign_or_unowned_values_do_not_authorize_reads(self):
        wire, _ = self.history()
        self.assertEqual(wire["payload"]["accountId"], "own-aureline")
        invalid = [
            request(3,"account_activity",accountId="own-aureline"),
            request(3,"account_match",accountId=self.first, matchId="v-3"),
            request(3,"account_match",accountId=self.first, matchId="l-1"),
            request(3,"account_match",accountId=self.second, matchId="l-1"),
            request(2,"account_activity",accountId=self.first),
            request(True,"account_activity",accountId=self.first),
            request(3,"account_activity",accountId=[]),
        ]
        for item in invalid:
            with self.subTest(command=item["command"]), self.assertRaises(unit.DemoReaderRefused):
                self.gate.admit(self.receipt,item)
        with self.assertRaises(unit.DemoReaderRefused):
            self.gate.admit(object(),request(3,"account_activity",accountId=self.first))
        ticket, _ = self.gate.admit(self.receipt,request(3,"account_activity",accountId=self.second))
        with self.assertRaises(unit.DemoReaderRefused):
            self.gate.admit(self.receipt,request(4,"account_match",accountId=self.first,matchId="v-1"))
        self.gate.complete(ticket, activity(3,"League of Legends","l-1"))
        with self.assertRaises(unit.DemoReaderRefused):
            self.gate.admit(self.receipt,request(4,"account_match",accountId=self.first,matchId="v-1"))
        _, wire = self.gate.admit(self.receipt,request(4,"account_match",accountId=self.second,matchId="l-1"))
        self.assertEqual(wire["payload"]["accountId"],"own-peaks")

    def test_no_batch_or_mutation_and_no_extra_renderer_fields(self):
        self.history()
        for item in [
            request(3,"account_match",accountId=self.first,matchIds=["v-1"]),
            request(3,"account_match",accountId=self.first,matchId="v-1",matchIds=["v-1"]),
            request(3,"account_activity",accountId=self.first,token="not-for-reader"),
            request(3,"pin",accountId=self.first), request(3,"lock"), request(3,"state"),
            request(3,"activity"), request(3,"update_account",accountId=self.first),
            request(3,"connect_riot_client",accountId=self.first),
        ]:
            with self.subTest(command=item["command"]), self.assertRaises(unit.DemoReaderRefused):
                self.gate.admit(self.receipt,item)

    def test_bad_rosters_and_private_shape_clear_existing_authority(self):
        for alter in [
            lambda row: row["accounts"][1].__setitem__("id","foreign-row"),
            lambda row: row["accounts"][0].__setitem__("owned",False),
            lambda row: row["accounts"][0].__setitem__("riotId","unapproved-identity"),
            lambda row: row["accounts"][0].__setitem__("puuid","unapproved-identity"),
            lambda row: row["accounts"][0].__setitem__("refresh_token","not-for-reader"),
            lambda row: row.__setitem__("activeAccountId","foreign-row"),
            lambda row: row.__setitem__("locked",True),
            lambda row: row["settings"].__setitem__("streamerMode",True),
        ]:
            current, out = self.gate.accept_snapshot(1, snapshot())
            alias = out["result"]["accounts"][0]["id"]
            broken = snapshot()
            alter(broken["result"])
            with self.assertRaisesRegex(unit.DemoReaderRefused,"^synthetic reader request refused$"):
                self.gate.accept_snapshot(1,broken)
            with self.assertRaises(unit.DemoReaderRefused):
                self.gate.admit(current,request(2,"account_activity",accountId=alias))

    def test_pending_reply_and_epoch_cannot_cross_revoke_or_replay(self):
        old, _ = self.gate.admit(self.receipt,request(2,"account_activity",accountId=self.first))
        self.gate.revoke()
        fresh, state = self.gate.accept_snapshot(1,snapshot())
        alias = state["result"]["accounts"][0]["id"]
        self.assertNotEqual(alias,self.first)
        new, _ = self.gate.admit(fresh,request(2,"account_activity",accountId=alias))
        with self.assertRaises(unit.DemoReaderRefused):
            self.gate.complete(old,activity(2,"VALORANT","v-1"))
        self.gate.complete(new,activity(2,"VALORANT","v-1"))
        with self.assertRaises(unit.DemoReaderRefused):
            self.gate.complete(new,activity(2,"VALORANT","v-1"))
        with self.assertRaises(unit.DemoReaderRefused):
            self.gate.admit(self.receipt,request(3,"account_activity",accountId=alias))

    def test_malformed_current_reply_revokes_and_never_returns_wrong_report(self):
        for malformed in [activity(3,"VALORANT","v-1"), activity(2,"VALORANT","v-1","v-1"),
                          activity(2,"VALORANT","l-1"),
                          {"id":2,"error":"not-for-reader"},
                          {"id":2,"result":{"matches":[],"connectionDays":[],"identities":[{"name":"not-for-reader"}],"ranks":[]}},
                          {"id":2,"result":{"matches":[],"connectionDays":[],"identities":[],"ranks":[],"matchBatchSize":40}}]:
            receipt, state = self.gate.accept_snapshot(1,snapshot())
            first = state["result"]["accounts"][0]["id"]
            ticket, _ = self.gate.admit(receipt,request(2,"account_activity",accountId=first))
            with self.assertRaisesRegex(unit.DemoReaderRefused,"^synthetic reader request refused$"):
                self.gate.complete(ticket,malformed)
            with self.assertRaises(unit.DemoReaderRefused):
                self.gate.admit(receipt,request(3,"account_activity",accountId=first))
        self.receipt, state = self.gate.accept_snapshot(1,snapshot())
        self.first = state["result"]["accounts"][0]["id"]
        self.history()
        ticket, _ = self.gate.admit(self.receipt,request(3,"account_match",accountId=self.first,matchId="v-1"))
        wrong = report(3)
        wrong["result"]["id"]="v-2"
        with self.assertRaises(unit.DemoReaderRefused):
            self.gate.complete(ticket,wrong)

    def test_missing_legitimate_report_advances_ticket_without_inventing_data(self):
        self.history()
        ticket, _ = self.gate.admit(self.receipt,request(3,"account_match",accountId=self.first,matchId="v-1"))
        self.assertEqual(self.gate.complete(ticket,{"id":3,"result":None}), {"id":3,"result":None})


if __name__ == "__main__":
    unittest.main()
