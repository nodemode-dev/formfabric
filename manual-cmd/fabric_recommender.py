import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "python"))

from formfabric.assist.cli import script  # noqa: E402

if __name__ == "__main__":
    sys.exit(script("fabric", sys.argv[1:], "python manual-cmd/fabric_recommender.py"))
