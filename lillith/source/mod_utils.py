import os
import logging
from datetime import datetime

def setup_logging():
    logging.basicConfig(
        filename='cyber_demon.log',
        level=logging.INFO,
        format='%(asctime)s - %(levelname)s - %(message)s'
    )
    return logging.getLogger(__name__)

def safe_call(func, *args, **kwargs):
    """Universal safe wrapper for all operations"""
    try:
        return func(*args, **kwargs)
    except Exception as e:
        logger = setup_logging()
        logger.error(f"Error in {func.__name__}: {e}")
        return None

def get_resource_path(filename):
    return os.path.join(os.path.dirname(__file__), filename)
