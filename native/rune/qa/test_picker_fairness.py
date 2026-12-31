import importlib.util
import json
from pathlib import Path
import unittest


HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("picker_qa", HERE / "summarize-picker-fairness.py")
QA = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(QA)
FIXTURE = json.loads((HERE / "picker-fairness-fixture.json").read_bytes())
OLD, QUEUED, LATEST = FIXTURE["pages"]


def event(i, page, offer, start, done, publish, terminal):
    return dict(id=i, page=page, offeredUs=offer, startedUs=start, doneUs=done,
                publishedUs=publish, terminal=terminal)


def frame(seq, at, ids=(), state="Drawn", item=3, screen=None):
    return dict(window="main", seq=seq, atUs=at, ordinals=list(ids), artRequest=item,
                outcome=state, screenUs=screen)


def slow_serial():
    return dict(
        schema=1, mode="virtual", fixtureSha256=QA.FIXTURE_SHA256, target=3,
        requests=[
            event(1, 0, 0, 0, 102_000, None, "dropped"),
            event(2, 1, 5_000, None, None, None, "superseded"),
            event(3, 2, 10_000, 102_100, 105_100, 106_000, "published"),
        ],
        frames=[
            frame(1, 10_001),
            frame(2, 106_100, LATEST, "Unchanged"),
            frame(3, 106_200, LATEST[::-1]),
            frame(4, 106_300, OLD, item=1),
            frame(5, 112_000, LATEST),
        ],
    )


class FairnessTests(unittest.TestCase):
    def test_slow_stale_inflight_remains_detectable_after_coalescing(self):
        result = QA.summarize(slow_serial(), FIXTURE)
        self.assertEqual(result["acceptedFrame"], ["main", 5])
        self.assertEqual(result["latestWaitUs"], 92_100)
        self.assertEqual(result["olderDecodeOverlapDuringWaitUs"], 92_000)
        self.assertEqual(result["decodeUs"], 3_000)
        self.assertEqual(result["readyToInstallUs"], 900)
        self.assertEqual(result["installToVerifiedDrawUs"], 6_000)
        self.assertEqual(result["requestToVerifiedDrawUs"], 102_000)
        self.assertFalse(result["withinQueueWaitBudget"])
        self.assertTrue(result["clockIsVirtual"])
        self.assertIsNone(result["requestToReportedDisplayUs"])
        self.assertEqual([result[k] for k in ("placeholderDraws", "wrongOrderedDraws", "staleDraws")],
                         [1, 1, 1])

    def test_parallel_old_decode_is_not_queue_wait(self):
        trace = slow_serial()
        latest = trace["requests"][-1]
        latest.update(startedUs=10_000, doneUs=13_000, publishedUs=14_000)
        result = QA.summarize(trace, FIXTURE)
        self.assertEqual(result["latestWaitUs"], 0)
        self.assertEqual(result["olderDecodeOverlapDuringWaitUs"], 0)
        self.assertTrue(result["withinQueueWaitBudget"])
        # Despite zero admission wait, the earlier frames do not attest the pixels.
        self.assertEqual(result["requestToVerifiedDrawUs"], 102_000)

    def test_short_cooperative_cancel_example_passes_virtual_budget_only(self):
        trace = slow_serial()
        trace["requests"][0]["doneUs"] = 14_000
        trace["requests"][-1].update(startedUs=14_100, doneUs=17_100, publishedUs=18_000)
        trace["frames"] = [frame(1, 10_001), frame(2, 19_000, LATEST)]
        result = QA.summarize(trace, FIXTURE)
        self.assertTrue(result["withinQueueWaitBudget"])
        self.assertEqual(result["olderDecodeOverlapDuringWaitUs"], 4_000)
        self.assertTrue(result["clockIsVirtual"])

    def test_placeholder_wrong_order_and_unchanged_cannot_satisfy_gate(self):
        trace = slow_serial()
        trace["frames"].pop()
        with self.assertRaisesRegex(ValueError, "no Drawn frame"):
            QA.summarize(trace, FIXTURE)

    def test_requires_matching_frame_for_display_timestamp(self):
        trace = slow_serial()
        trace["mode"] = "nonInputDxgi"
        trace["frames"].append(frame(6, 117_000, LATEST, screen=117_880))
        self.assertIsNone(QA.summarize(trace, FIXTURE)["requestToReportedDisplayUs"])
        trace["frames"][-2]["screenUs"] = 113_400
        self.assertEqual(QA.summarize(trace, FIXTURE)["requestToReportedDisplayUs"], 103_400)

    def test_headless_never_passes_display_timestamp(self):
        trace = slow_serial()
        trace["mode"] = "headlessCpu"
        trace["frames"][-1]["screenUs"] = 113_400
        with self.assertRaisesRegex(ValueError, "must stay null"):
            QA.summarize(trace, FIXTURE)

    def test_wrong_privacy_scope_unterminated_worker_and_wrong_fixture_rejected(self):
        trace = slow_serial()
        trace["requests"][1]["query"] = "fixture marker not allowed in trace"
        with self.assertRaisesRegex(ValueError, "unexpected trace fields"):
            QA.summarize(trace, FIXTURE)
        trace = slow_serial()
        trace["requests"][0]["doneUs"] = None
        with self.assertRaisesRegex(ValueError, "unterminated worker"):
            QA.summarize(trace, FIXTURE)
        different = dict(FIXTURE, staleBudgetUs=16668)
        with self.assertRaisesRegex(ValueError, "unexpected QA fixture version"):
            QA.summarize(slow_serial(), different)

    def test_canceled_final_target_has_no_success(self):
        trace = slow_serial()
        trace["requests"][-1].update(terminal="canceled", publishedUs=None)
        with self.assertRaisesRegex(ValueError, "did not publish"):
            QA.summarize(trace, FIXTURE)

    def test_union_older_overlaps_without_double_count(self):
        trace = slow_serial()
        trace["requests"][1].update(startedUs=6_000, doneUs=65_000, terminal="dropped")
        result = QA.summarize(trace, FIXTURE)
        self.assertEqual(result["olderDecodeOverlapDuringWaitUs"], 92_000)


if __name__ == "__main__":
    unittest.main()
