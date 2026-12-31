"""CLI compatibility entry point for glance_tools.transport."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.transport import main
    else:
        from glance_tools.transport import main
    main()
