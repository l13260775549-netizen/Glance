"""Run native full-screen integration checks on an isolated profile."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.game_mode import main
    else:
        from glance_tools.game_mode import main
    main()
