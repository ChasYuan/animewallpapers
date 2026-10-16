import tempfile
from pathlib import Path
import unittest
from unittest.mock import patch
from measure_download_transport import MARKERS, require_binary, run, validate


class TransportValidationTests(unittest.TestCase):
    def test_old_empty_and_single_protocol_binary_are_rejected_before_execution_or_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / 'old'
            for body in (b'', b'old', *MARKERS):
                binary.write_bytes(body)
                with patch('measure_download_transport.subprocess.run') as execute:
                    with self.assertRaisesRegex(ValueError, 'transport_test_binary_required'):
                        run(binary, root / 'output')
                    execute.assert_not_called()
                    self.assertFalse((root / 'output').exists())
            binary.write_bytes(b'\0'.join(MARKERS))
            require_binary(binary)

    def test_incomplete_duplicate_false_and_malformed_proofs_cannot_pass(self):
        proofs = []
        for case in ('Disconnect', 'Timeout', 'Cancel', 'QueuedCancel'):
            proofs.append({'case': case, 'passed': True, 'networkReleased': True, 'noPrematureFile': True, 'sentinelPreserved': True,
                           'requests': 2, 'expectedBytes': 648, 'prefixBytes': 324, 'oldTaskId': 1, 'newTaskId': 2,
                           'restartVerified': True, 'sourceFailure': 'cancelled' if case == 'Cancel' else 'network',
                           'maxActive': 2, 'thirdRejected': True, 'queuedRequestNotSent': True, 'queuedSlotReleased': True})
        validate(proofs)
        for bad in ([], [None], [{'case':[]}], proofs[:3], proofs[:3] + [proofs[0]],
                    [{**proofs[0], 'requests': 3}, *proofs[1:]],
                    [{**proofs[0], 'prefixBytes': True}, *proofs[1:]],
                    [{**proofs[0], 'restartVerified': False}, *proofs[1:]],
                    [*proofs[:3], {**proofs[3], 'queuedRequestNotSent': False}]):
            with self.assertRaises(ValueError):
                validate(bad)


if __name__ == '__main__':
    unittest.main()
