"""CLI compatibility entry point for glance_tools.profile."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.profile import main
    else:
        from glance_tools.profile import main
    main()
