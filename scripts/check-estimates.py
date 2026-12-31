"""Keep the command line and the historical runpy replay helpers available."""
if __package__:
    from .glance_tools.progress import estimates, replay as playback
else:
    # Unlike direct script execution, runpy.run_path does not add scripts to sys.path.
    import sys
    from pathlib import Path
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    try:
        from glance_tools.progress import estimates, replay as playback
    finally:
        sys.path.pop(0)

TOOLS, STEPS, FLAGS = estimates.TOOLS, playback.STEPS, playback.FLAGS
open_index, histories = estimates.open_index, estimates.histories
replay, metrics, main = playback.replay, playback.metrics, estimates.main

if __name__ == "__main__":
    main()
