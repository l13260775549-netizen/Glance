"""CLI compatibility entry point for glance_tools.desktop."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.desktop import main
    else:
        from glance_tools.desktop import main
    main()
